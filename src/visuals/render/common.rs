// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

use crate::util::lerp;
use bytemuck::{Pod, Zeroable};
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::{Paragraph as _, Text as IcedText};
use iced::{Border, Color, Point, Rectangle, Renderer, Size};
use std::collections::HashMap;

const SDF_VERTICES_PER_INSTANCE: u32 = 4;

pub(crate) fn scroll_delta_lines(delta: iced::mouse::ScrollDelta) -> f32 {
    match delta {
        iced::mouse::ScrollDelta::Lines { y, .. } => y,
        iced::mouse::ScrollDelta::Pixels { y, .. } => y / 50.0,
    }
}

#[derive(Clone, Copy)]
pub struct ClipTransform {
    origin: [f32; 2],
    scale: [f32; 2],
}

impl ClipTransform {
    pub fn from_bounds(bounds: Rectangle) -> Self {
        Self {
            origin: [bounds.x, bounds.y],
            scale: [2.0 / bounds.width.max(1.0), 2.0 / bounds.height.max(1.0)],
        }
    }

    pub fn to_clip(self, x: f32, y: f32) -> [f32; 2] {
        [
            (x - self.origin[0]) * self.scale[0] - 1.0,
            1.0 - (y - self.origin[1]) * self.scale[1],
        ]
    }
}

// Clockwise quarter turns of a pane. Content is laid out unturned in
// `frame`, which shares the pane's origin and swaps its size on odd
// turns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct QuarterTurn(u8);

impl QuarterTurn {
    pub fn new(rotation: i8) -> Self {
        Self(rotation.rem_euclid(4) as u8)
    }

    pub fn turns(self) -> u8 {
        self.0
    }

    pub fn swaps_axes(self) -> bool {
        self.0 % 2 == 1
    }

    // Whether the frame's y axis runs against its screen axis.
    pub fn flips_y(self) -> bool {
        matches!(self.0, 1 | 2)
    }

    pub fn frame_size(self, size: Size) -> Size {
        if self.swaps_axes() {
            Size::new(size.height, size.width)
        } else {
            size
        }
    }

    pub fn frame(self, bounds: Rectangle) -> Rectangle {
        Rectangle::new(bounds.position(), self.frame_size(bounds.size()))
    }

    fn point_to_screen(self, bounds: Rectangle, p: Point) -> Point {
        let (u, v) = (p.x - bounds.x, p.y - bounds.y);
        let (x, y) = match self.0 {
            0 => return p,
            1 => (bounds.width - v, u),
            2 => (bounds.width - u, bounds.height - v),
            _ => (v, bounds.height - u),
        };
        Point::new(bounds.x + x, bounds.y + y)
    }

    pub fn to_screen(self, bounds: Rectangle, r: Rectangle) -> Rectangle {
        let a = self.point_to_screen(bounds, r.position());
        let b = self.point_to_screen(bounds, r.position() + r.size().into());
        Rectangle::new(
            Point::new(a.x.min(b.x), a.y.min(b.y)),
            self.frame_size(r.size()),
        )
    }

    pub fn to_frame(self, bounds: Rectangle, p: Point) -> Point {
        Self((4 - self.0) % 4).point_to_screen(self.frame(bounds), p)
    }
}

crate::macros::default_struct! {
    #[derive(Clone, Copy, Debug)]
    pub struct LoopCursor {
        // Unbounded until the first draw.
        pub period: f64 = f64::INFINITY,
        pub position: f64 = 0.0,
    }
}

impl LoopCursor {
    // Scrolling keeps the cursor after the held columns, where a loop then starts. Across a loop's
    // period changes, keeps the cursor's column, clamped to the far edge, so only the oldest
    // columns, just ahead of it, are cut or uncovered.
    pub fn anchor(&mut self, looping: bool, period: f64, held: f64) {
        let position = match self.column() {
            _ if !looping => held,
            _ if self.period == period => return,
            _ if self.position <= self.period => self.position,
            // Later laps reach the far edge as column 0.
            0.0 => self.period,
            column => column,
        }
        .min(period);
        *self = Self { period, position };
    }

    pub fn column(self) -> f64 {
        self.position.rem_euclid(self.period)
    }
}

pub fn lane_bounds(bounds: Rectangle, count: usize, index: usize) -> Option<Rectangle> {
    let height = bounds.height / count as f32;
    bounds.intersection(&Rectangle {
        y: bounds.y + index as f32 * height,
        height,
        ..bounds
    })
}

pub fn amplitude_y(lane: Rectangle, amplitude: f32) -> f32 {
    lane.center_y() - amplitude * (lane.height * 0.5)
}

pub(in crate::visuals) fn text<C>(content: C, px: f32, bounds: Size) -> IcedText<C> {
    use iced::advanced::text;
    text::Text {
        content,
        bounds,
        size: iced::Pixels(px),
        font: iced::Font::default(),
        align_x: iced::alignment::Horizontal::Left.into(),
        align_y: iced::alignment::Vertical::Top,
        line_height: text::LineHeight::default(),
        shaping: text::Shaping::Basic,
        wrapping: text::Wrapping::None,
    }
}

pub(in crate::visuals) fn paragraph(content: &str, px: f32, bounds: Size) -> Paragraph {
    Paragraph::with_text(text(content, px, bounds))
}

pub(crate) fn fill_rect(r: &mut Renderer, bounds: Rectangle, color: Color) {
    fill_bordered_rect(r, bounds, color, Border::default(), true);
}

/// A rectangle shaded from `top` at its upper edge to `bottom` at its lower edge.
pub(crate) fn fill_vertical_gradient(
    r: &mut Renderer,
    bounds: Rectangle,
    top: Color,
    bottom: Color,
) {
    use iced::advanced::{Renderer as _, renderer::Quad};
    use iced::gradient::{Gradient, Linear};
    // iced measures the angle from straight up, so half a turn runs top to bottom.
    let gradient = Linear::new(iced::Radians::PI)
        .add_stop(0.0, top)
        .add_stop(1.0, bottom);
    r.fill_quad(
        Quad {
            bounds,
            snap: true,
            ..Default::default()
        },
        Gradient::Linear(gradient),
    );
}

pub(crate) fn fill_bordered_rect(
    r: &mut Renderer,
    bounds: Rectangle,
    color: Color,
    border: Border,
    snap: bool,
) {
    use iced::advanced::{Renderer as _, renderer::Quad};
    r.fill_quad(
        Quad {
            bounds,
            border,
            snap,
            ..Default::default()
        },
        color,
    );
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Pod, Zeroable)]
pub struct SdfInstance {
    p0: [f32; 2],
    p1: [f32; 2],
    color0: [f32; 4],
    color1: [f32; 4],
    params: [f32; 4],
}

impl SdfInstance {
    // Primitive tags, plus TURN per clockwise quarter turn.
    const BASELINE: f32 = 1.0;
    const LINE: f32 = 2.0;
    const RADIAL_DOT: f32 = 3.0;
    const COLUMNS: f32 = 4.0;
    const TURN: f32 = 8.0;
}

const _: () = assert!(SdfInstance::COLUMNS < SdfInstance::TURN);

// Turns instances built in `turn.frame(bounds)` with a clip transform
// of that frame so they fill `bounds`. The shader turns each
// primitive after expanding it, so fills and gradients keep their
// frame axes.
pub(in crate::visuals) fn turn_instances(instances: &mut [SdfInstance], turn: QuarterTurn) {
    if turn.0 == 0 {
        return;
    }
    let tag = SdfInstance::TURN * f32::from(turn.0);
    for instance in instances {
        instance.params[3] = instance.params[3] % SdfInstance::TURN + tag;
    }
}

pub fn quad_instance(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    clip: ClipTransform,
    color: [f32; 4],
) -> SdfInstance {
    gradient_quad_instance(x0, y0, x1, y1, clip, color, color)
}

// A strip across a shared edge. Blending the two coverages together avoids
// dark seams from compositing two independently antialiased rectangles.
pub(in crate::visuals) fn column_pair_instance(
    x: [f32; 3],
    columns: [([f32; 2], [f32; 4]); 2],
    clip: ClipTransform,
) -> SdfInstance {
    let [(p0, color0), (p1, color1)] =
        columns.map(|(span, color)| (span.map(|y| clip.to_clip(0.0, y)[1]), color));
    let [left, edge, right] = x.map(|x| clip.to_clip(x, 0.0)[0]);
    SdfInstance {
        p0,
        p1,
        color0,
        color1,
        params: [left, edge, right, SdfInstance::COLUMNS],
    }
}

pub(in crate::visuals) fn gradient_quad_instance(
    x0: f32,
    y0: f32,
    x1: f32,
    y1: f32,
    clip: ClipTransform,
    top: [f32; 4],
    bottom: [f32; 4],
) -> SdfInstance {
    SdfInstance {
        p0: clip.to_clip(x0, y0),
        p1: clip.to_clip(x1, y1),
        color0: top,
        color1: bottom,
        params: [0.0; 4],
    }
}

pub(in crate::visuals) fn baseline_segment_instance(
    p0: (f32, f32),
    p1: (f32, f32),
    baseline: f32,
    clip: ClipTransform,
    [color0, color1]: [[f32; 4]; 2],
    fade: bool,
    [weight0, weight1]: [f32; 2],
) -> SdfInstance {
    // `weight0` / `weight1` scale the alpha at `p0` / `p1`, interpolated across the segment. With
    // `fade` the colours run from the trace (color0) to the baseline (color1), so the weights
    // travel in `params` (y = 1 + weight1, z = weight0); otherwise they scale each end's colour.
    let (color0, color1, flag, weight0) = if fade {
        (
            color0,
            color1,
            1.0 + weight1.clamp(0.0, 1.0),
            weight0.clamp(0.0, 1.0),
        )
    } else {
        (
            crate::util::color::rgba_scale_alpha(color0, weight0),
            crate::util::color::rgba_scale_alpha(color1, weight1),
            0.0,
            0.0,
        )
    };
    SdfInstance {
        p0: clip.to_clip(p0.0, p0.1),
        p1: clip.to_clip(p1.0, p1.1),
        color0,
        color1,
        params: [
            1.0 - (baseline - clip.origin[1]) * clip.scale[1],
            flag,
            weight0,
            SdfInstance::BASELINE,
        ],
    }
}

pub fn line_instance(
    p0: (f32, f32),
    p1: (f32, f32),
    color0: [f32; 4],
    color1: [f32; 4],
    width: f32,
    clip: ClipTransform,
) -> SdfInstance {
    let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
    let scale = (dx * dx + dy * dy).max(1e-12).sqrt().recip() * (width * 0.5 + 1.0);
    SdfInstance {
        p0: clip.to_clip(p0.0, p0.1),
        p1: clip.to_clip(p1.0, p1.1),
        color0,
        color1,
        params: [
            -dy * scale * clip.scale[0],
            -dx * scale * clip.scale[1],
            width * 0.5,
            SdfInstance::LINE,
        ],
    }
}

#[derive(Clone, Copy)]
pub struct RadialDotTemplate(SdfInstance);

impl RadialDotTemplate {
    pub fn new(
        center_radius: [f32; 3],
        scale: f32,
        dot_radius: f32,
        clip: ClipTransform,
        additive: bool,
    ) -> Self {
        let center = clip.to_clip(center_radius[0], center_radius[1]);
        Self(SdfInstance {
            p0: [0.0; 2],
            p1: [clip.scale[0], -clip.scale[1]],
            color0: [0.0; 4],
            color1: [
                center[0],
                center[1],
                center_radius[2] * clip.scale[0],
                -center_radius[2] * clip.scale[1],
            ],
            params: [
                dot_radius,
                if additive { 1.0 } else { 0.0 },
                scale,
                SdfInstance::RADIAL_DOT,
            ],
        })
    }

    pub fn instance(self, point: (f32, f32), color: [f32; 4]) -> SdfInstance {
        SdfInstance {
            p0: [point.0, point.1],
            color0: color,
            ..self.0
        }
    }
}

pub fn extend_aa_line_list(
    out: &mut Vec<SdfInstance>,
    pts: &[(f32, f32)],
    stroke: f32,
    color: [f32; 4],
    clip: ClipTransform,
) {
    let width = stroke.max(0.1);
    for &[p0, p1] in pts.array_windows() {
        let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
        if (dx * dx + dy * dy) >= 1e-8 {
            out.push(line_instance(p0, p1, color, color, width, clip));
        }
    }
}

pub fn extend_filled_line(
    out: &mut Vec<SdfInstance>,
    pts: &[(f32, f32)],
    baseline: f32,
    stroke: f32,
    line: [f32; 4],
    fill: [[f32; 4]; 2],
    clip: ClipTransform,
) {
    extend_filled_line_faded(out, pts, baseline, stroke, line, fill, clip, 0.0);
}

/// `extend_filled_line` whose ends dissolve: alpha ramps from 0 at either end of the trace to
/// full over `fade` (a share of the trace's width), so it fades out instead of stopping.
#[allow(clippy::too_many_arguments)]
pub fn extend_filled_line_faded(
    out: &mut Vec<SdfInstance>,
    pts: &[(f32, f32)],
    baseline: f32,
    stroke: f32,
    line: [f32; 4],
    fill: [[f32; 4]; 2],
    clip: ClipTransform,
    fade: f32,
) {
    extend_faded_fill(out, pts, baseline, fill, clip, fade);
    extend_faded_line(out, pts, stroke, line, clip, fade);
}

/// The alpha weight at `x` of a trace spanning `pts` whose ends fade over `fade` of its width:
/// 0 at either end, 1 inside.
fn end_fade(pts: &[(f32, f32)], fade: f32) -> impl Fn(f32) -> f32 {
    let (left, right) = match (pts.first(), pts.last()) {
        (Some(&(a, _)), Some(&(b, _))) => (a.min(b), a.max(b)),
        _ => (0.0, 0.0),
    };
    let span = (right - left).max(1.0) * fade;
    move |x: f32| {
        if fade <= 0.0 {
            1.0
        } else {
            ((x - left).min(right - x) / span).clamp(0.0, 1.0)
        }
    }
}

/// The fill under a trace, from the trace to `baseline`, its ends faded as `extend_faded_line`.
pub fn extend_faded_fill(
    out: &mut Vec<SdfInstance>,
    pts: &[(f32, f32)],
    baseline: f32,
    fill: [[f32; 4]; 2],
    clip: ClipTransform,
    fade: f32,
) {
    let weight = end_fade(pts, fade);
    // Each end of a fill segment takes its own fade weight, so a long flat segment fades
    // smoothly instead of in steps (one weight per segment drew hard-edged blocks).
    let mut push_fill = |p0: (f32, f32), p1: (f32, f32)| {
        out.push(baseline_segment_instance(
            p0,
            p1,
            baseline,
            clip,
            fill,
            true,
            [weight(p0.0), weight(p1.0)],
        ))
    };
    for &[p0, p1] in pts.array_windows() {
        let (d0, d1) = (p0.1 - baseline, p1.1 - baseline);
        if d0 * d1 < 0.0 {
            let crossing = (lerp(p0.0, p1.0, d0 / (d0 - d1)), baseline);
            push_fill(p0, crossing);
            push_fill(crossing, p1);
        } else {
            push_fill(p0, p1);
        }
    }
}

/// The trace itself: one anti-aliased segment per pair of points, its ends faded.
pub fn extend_faded_line(
    out: &mut Vec<SdfInstance>,
    pts: &[(f32, f32)],
    stroke: f32,
    line: [f32; 4],
    clip: ClipTransform,
    fade: f32,
) {
    let weight = end_fade(pts, fade);
    let scaled = |color: [f32; 4], x: f32| crate::util::color::rgba_scale_alpha(color, weight(x));
    let width = stroke.max(0.1);
    for &[p0, p1] in pts.array_windows() {
        let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
        if (dx * dx + dy * dy) >= 1e-8 {
            let colors = [scaled(line, p0.0), scaled(line, p1.0)];
            out.push(line_instance(p0, p1, colors[0], colors[1], width, clip));
        }
    }
}

/// The keyline's alpha: a crust shadow under a line keeps it readable over a bright light.
pub const KEYLINE_ALPHA: f32 = 0.55;
/// Keyline widths are given for a window this tall, and scale with the window's height.
pub const KEYLINE_REFERENCE_HEIGHT: f32 = 1440.0;
// How far a keyline span's top and bottom ends feather out (px): the quads that draw it have
// no anti-aliasing of their own, and a hard-stepped shadow edge shows, on video above all.
const KEYLINE_FEATHER: f32 = 1.0;

/// The keyline's colour: the backdrop's own ground (Catppuccin Mocha crust) at `KEYLINE_ALPHA`.
pub fn keyline_color() -> [f32; 4] {
    // The ground is opaque, so scaling its alpha sets it.
    crate::util::color::rgba_scale_alpha(
        crate::util::color::color_to_rgba(crate::visuals::halo::GROUND),
        KEYLINE_ALPHA,
    )
}

/// A keyline `reference` px wide in a 1440-px-tall window, for a window `window_height` tall.
pub fn keyline_width(reference: f32, window_height: f32) -> f32 {
    reference * window_height.max(1.0) / KEYLINE_REFERENCE_HEIGHT
}

/// A shadow `width` wide under a path that runs along x (either way), drawn as the union of
/// its stroke: one span per pixel column, from the path's lowest point within `width / 2` of
/// the column to its highest, with round ends. Each pixel is covered once, so `color`'s alpha
/// holds where a stroke of one quad per segment would compound: under a trace drawn as each
/// column's extremes, those quads stack several deep. The span's ends feather over a pixel;
/// its alpha follows the trace's end fade. `spans` is scratch space.
#[allow(clippy::too_many_arguments)]
pub fn extend_keyline(
    out: &mut Vec<SdfInstance>,
    spans: &mut Vec<f32>,
    pts: &[(f32, f32)],
    width: f32,
    color: [f32; 4],
    clip: ClipTransform,
    fade: f32,
) {
    extend_keyline_sunk(out, spans, pts, width, color, clip, fade, None);
}

/// How a line fades where it sinks below a floor: full at `floor` (a y in px, down is +), gone
/// `depth` px below it, smoothly.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sink {
    pub floor: f32,
    pub depth: f32,
}

impl Sink {
    pub fn weight(self, y: f32) -> f32 {
        let t = ((y - self.floor) / self.depth.max(1e-3)).clamp(0.0, 1.0);
        1.0 - t * t * (3.0 - 2.0 * t)
    }
}

/// `extend_aa_line_list` with each point's colour from `color`: a segment blends between its
/// ends' colours. With a `sink`, it also fades out below the sink's floor: each segment is cut
/// where it reaches the fade's full depth and split inside the fade (`sunk_pieces`), each
/// piece's ends weighted by their own depth. Pieces clear at both ends are left out.
pub fn extend_coloured_line(
    out: &mut Vec<SdfInstance>,
    pts: &[(f32, f32)],
    stroke: f32,
    clip: ClipTransform,
    sink: Option<Sink>,
    color: impl Fn((f32, f32)) -> [f32; 4],
) {
    let width = stroke.max(0.1);
    let weighted = |p: (f32, f32)| {
        let c = color(p);
        sink.map_or(c, |sink| {
            crate::util::color::rgba_scale_alpha(c, sink.weight(p.1))
        })
    };
    let mut piece = |p0: (f32, f32), p1: (f32, f32)| {
        let (dx, dy) = (p1.0 - p0.0, p1.1 - p0.1);
        let (c0, c1) = (weighted(p0), weighted(p1));
        if (dx * dx + dy * dy) >= 1e-8 && (c0[3] > 0.0 || c1[3] > 0.0) {
            out.push(line_instance(p0, p1, c0, c1, width, clip));
        }
    };
    for &[p0, p1] in pts.array_windows() {
        match sink {
            Some(sink) => sunk_pieces(p0, p1, sink, &mut piece),
            None => piece(p0, p1),
        }
    }
}

/// The parts of the segment `p0`-`p1` a sunk line draws: cut where it reaches the fade's full
/// depth (below that it is clear), and split inside the fade so no piece spans more than a
/// quarter of it. A piece's colour blends linearly between its ends, so a long steep segment
/// drawn whole would carry the fade's alpha far past its depth.
pub fn sunk_pieces(
    p0: (f32, f32),
    p1: (f32, f32),
    sink: Sink,
    mut piece: impl FnMut((f32, f32), (f32, f32)),
) {
    let end = sink.floor + sink.depth.max(1e-3);
    if p0.1 > end && p1.1 > end {
        return;
    }
    // From the point inside to the one past the end, cut at the end.
    let cut = |inside: (f32, f32), outside: (f32, f32)| {
        let t = (end - inside.1) / (outside.1 - inside.1);
        (inside.0 + (outside.0 - inside.0) * t, end)
    };
    let (a, b) = (
        if p0.1 > end { cut(p1, p0) } else { p0 },
        if p1.1 > end { cut(p0, p1) } else { p1 },
    );
    let zone = |y: f32| y.clamp(sink.floor, end);
    let span = (zone(b.1) - zone(a.1)).abs();
    let count = ((span / (sink.depth.max(1e-3) * 0.25)).ceil() as usize).clamp(1, 8);
    let at = |t: f32| (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t);
    for i in 0..count {
        piece(
            at(i as f32 / count as f32),
            at((i + 1) as f32 / count as f32),
        );
    }
}

/// `extend_aa_line_list` fading out below `sink`'s floor (`extend_coloured_line` in one colour).
pub fn extend_sunk_line(
    out: &mut Vec<SdfInstance>,
    pts: &[(f32, f32)],
    stroke: f32,
    color: [f32; 4],
    clip: ClipTransform,
    sink: Sink,
) {
    extend_coloured_line(out, pts, stroke, clip, Some(sink), |_| color);
}

/// `extend_keyline` that, given a `sink`, fades each column by the depth of its top below the
/// floor, so it goes no deeper than the line it shadows.
#[allow(clippy::too_many_arguments)]
pub fn extend_keyline_sunk(
    out: &mut Vec<SdfInstance>,
    spans: &mut Vec<f32>,
    pts: &[(f32, f32)],
    width: f32,
    color: [f32; 4],
    clip: ClipTransform,
    fade: f32,
    sink: Option<Sink>,
) {
    let Some((left, columns)) = keyline_spans(pts, width, spans) else {
        return;
    };
    let weight = end_fade(pts, fade);
    let half = KEYLINE_FEATHER * 0.5;
    for (c, &[top, bottom]) in spans[2 * columns..].as_chunks::<2>().0.iter().enumerate() {
        let x0 = left + c as f32;
        let sunk = sink.map_or(1.0, |sink| sink.weight(top));
        let alpha = color[3] * weight(x0 + 0.5) * sunk;
        if top.is_nan() || alpha <= 0.0 {
            continue;
        }
        let x1 = x0 + 1.0;
        let solid = [color[0], color[1], color[2], alpha];
        let clear = [color[0], color[1], color[2], 0.0];
        out.push(gradient_quad_instance(
            x0,
            top - half,
            x1,
            top + half,
            clip,
            clear,
            solid,
        ));
        if bottom - half > top + half {
            out.push(quad_instance(
                x0,
                top + half,
                x1,
                bottom - half,
                clip,
                solid,
            ));
        }
        out.push(gradient_quad_instance(
            x0,
            bottom - half,
            x1,
            bottom + half,
            clip,
            solid,
            clear,
        ));
    }
}

/// The keyline's spans: per pixel column from the path's leftmost x, the top and bottom of the
/// stroke's union. Fills `spans` with each column's path extremes, then the union's (top,
/// bottom) pairs after them (NaN where the path never comes within reach); returns the first
/// column's x and the number of columns.
fn keyline_spans(pts: &[(f32, f32)], width: f32, spans: &mut Vec<f32>) -> Option<(f32, usize)> {
    let (&(a, _), &(b, _)) = (pts.first()?, pts.last()?);
    let (left, right) = (a.min(b), a.max(b));
    if right - left < 1e-3 || width <= 0.0 {
        return None;
    }
    let columns = (right - left).ceil() as usize;
    let column = |x: f32| ((x - left).floor().max(0.0) as usize).min(columns - 1);
    spans.clear();
    spans.resize(4 * columns, f32::NAN);
    // Each column's lowest and highest y (screen y grows downward), interleaved.
    let mut extend = |c: usize, y: f32| {
        let (lo, hi) = (spans[2 * c], spans[2 * c + 1]);
        spans[2 * c] = if lo.is_nan() { y } else { lo.min(y) };
        spans[2 * c + 1] = if hi.is_nan() { y } else { hi.max(y) };
    };
    for &[p, q] in pts.array_windows() {
        let ((x0, y0), (x1, y1)) = if p.0 <= q.0 { (p, q) } else { (q, p) };
        if !(y0.is_finite() && y1.is_finite()) {
            continue;
        }
        for c in column(x0)..=column(x1) {
            if x1 > x0 {
                let at = |x: f32| y0 + (y1 - y0) * ((x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                extend(c, at(x0.max(left + c as f32)));
                extend(c, at(x1.min(left + c as f32 + 1.0)));
            } else {
                extend(c, y0);
                extend(c, y1);
            }
        }
    }
    // The union: a disc of `radius` swept along the path, measured between column centres.
    let radius = width * 0.5;
    let reach = radius.floor() as usize;
    for c in 0..columns {
        let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
        for n in c.saturating_sub(reach)..=(c + reach).min(columns - 1) {
            let (lo, hi) = (spans[2 * n], spans[2 * n + 1]);
            if lo.is_nan() {
                continue;
            }
            let dx = n.abs_diff(c) as f32;
            let rise = (radius * radius - dx * dx).max(0.0).sqrt();
            top = top.min(lo - rise);
            bottom = bottom.max(hi + rise);
        }
        if top.is_finite() {
            spans[2 * columns + 2 * c] = top;
            spans[2 * columns + 2 * c + 1] = bottom;
        }
    }
    Some((left, columns))
}

#[cfg(test)]
mod keyline_tests {
    use super::*;

    fn union(pts: &[(f32, f32)], width: f32) -> Vec<(f32, f32)> {
        let mut spans = Vec::new();
        let (_, columns) = keyline_spans(pts, width, &mut spans).unwrap();
        spans[2 * columns..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|&[top, bottom]| (top, bottom))
            .collect()
    }

    #[test]
    fn a_flat_line_gets_a_band_as_wide_as_the_keyline() {
        for (top, bottom) in union(&[(0.0, 50.0), (40.0, 50.0)], 4.5) {
            assert!((top - 47.75).abs() < 1e-4 && (bottom - 52.25).abs() < 1e-4);
        }
    }

    #[test]
    fn a_trace_drawn_as_column_extremes_gets_one_span_per_column() {
        // 0.1's scope: each column's min and max, so the path zig-zags 0..10 in every column.
        let pts: Vec<_> = (0..100)
            .flat_map(|c| [(c as f32 + 0.5, 0.0), (c as f32 + 0.5, 10.0)])
            .collect();
        let spans = union(&pts, 4.5);
        // Columns start at the path's first x: 0.5 to 99.5 is 99 of them.
        assert_eq!(spans.len(), 99);
        for (top, bottom) in &spans[3..96] {
            assert!(
                (top + 2.25).abs() < 1e-4 && (bottom - 12.25).abs() < 1e-4,
                "{top} {bottom}"
            );
        }
    }

    #[test]
    fn a_spike_gets_round_ends_and_either_direction_draws_the_same() {
        let pts = [
            (0.0, 50.0),
            (20.0, 50.0),
            (20.5, 30.0),
            (21.0, 50.0),
            (40.0, 50.0),
        ];
        let spans = union(&pts, 5.0);
        // The spike's column reaches the full radius above its tip; a column 2 px away, less.
        assert!((spans[20].0 - 27.5).abs() < 1e-3, "{:?}", spans[20]);
        let two_away = spans[22].0;
        assert!(two_away > 27.5 && two_away < 50.0 - 2.5, "{two_away}");
        let reversed: Vec<_> = pts.iter().rev().copied().collect();
        assert_eq!(union(&reversed, 5.0), spans);
    }

    #[test]
    fn a_sunk_line_fades_out_below_the_floor_and_is_untouched_above_it() {
        let sink = Sink {
            floor: 100.0,
            depth: 40.0,
        };
        assert_eq!(sink.weight(50.0), 1.0);
        assert_eq!(sink.weight(100.0), 1.0);
        assert!((sink.weight(120.0) - 0.5).abs() < 1e-6);
        assert_eq!(sink.weight(140.0), 0.0);
        // A line from above the floor down to well below it: nothing drawn past the depth.
        let pts: Vec<_> = (0..=20)
            .map(|i| (i as f32 * 10.0, 60.0 + i as f32 * 10.0))
            .collect();
        let clip = ClipTransform::from_bounds(Rectangle::new(
            iced::Point::ORIGIN,
            iced::Size::new(200.0, 300.0),
        ));
        let mut out = Vec::new();
        extend_sunk_line(&mut out, &pts, 2.0, [1.0; 4], clip, sink);
        let mut plain = Vec::new();
        extend_aa_line_list(&mut plain, &pts, 2.0, [1.0; 4], clip);
        assert_eq!(out.len(), 8, "segments ending at or above 140 px");
        // A long steep segment straight through the fade: cut at its depth and split in it, so
        // nothing is drawn past 140 px and the alpha follows the fade, not the segment's length.
        let mut steep = Vec::new();
        extend_sunk_line(
            &mut steep,
            &[(0.0, 90.0), (10.0, 600.0)],
            2.0,
            [1.0; 4],
            clip,
            sink,
        );
        assert!(steep.len() >= 4, "{}", steep.len());
        // The clip maps y in 0..300 to 1..-1.
        let y = |clip_y: f32| (1.0 - clip_y) * 150.0;
        let (a, b) = (y(steep[0].p0[1]), y(steep.last().unwrap().p1[1]));
        assert!(
            (a - 90.0).abs() < 1e-2 && (b - 140.0).abs() < 1e-2,
            "{a} {b}"
        );
        let bytes = |v: &[SdfInstance]| bytemuck::cast_slice::<_, u8>(v).to_vec();
        assert_eq!(
            bytes(&out[..4]),
            bytes(&plain[..4]),
            "above the floor: the plain line"
        );
    }

    #[test]
    fn the_keyline_fades_with_the_trace_and_spans_never_overlap() {
        let pts: Vec<_> = (0..=200)
            .map(|x| (x as f32, 50.0 + (x as f32 * 0.2).sin() * 20.0))
            .collect();
        let clip = ClipTransform::from_bounds(Rectangle::new(
            iced::Point::ORIGIN,
            iced::Size::new(200.0, 100.0),
        ));
        let mut out = Vec::new();
        extend_keyline(
            &mut out,
            &mut Vec::new(),
            &pts,
            5.0,
            [0.0, 0.0, 0.0, 0.55],
            clip,
            0.08,
        );
        // Within a column: feather, core, feather, end to end.
        for column in out.chunks(3).filter(|c| c.len() == 3) {
            let [top, core, bottom] = [&column[0], &column[1], &column[2]];
            assert_eq!(top.p1[1], core.p0[1]);
            assert_eq!(core.p1[1], bottom.p0[1]);
        }
        // Full alpha in the middle, none at the ends, never above the keyline's own alpha.
        let alphas: Vec<f32> = out.iter().map(|i| i.color0[3].max(i.color1[3])).collect();
        assert!(alphas.iter().all(|&a| a <= 0.55 + 1e-6));
        assert!(alphas.iter().any(|&a| (a - 0.55).abs() < 1e-6));
        assert!(alphas[..3].iter().all(|&a| a < 0.1));
    }
}

#[derive(Default)]
pub struct GeometryScratch {
    pub instances: Vec<SdfInstance>,
    pub points: Vec<(f32, f32)>,
    pub points2: Vec<(f32, f32)>,
    pub scalars: Vec<f32>,
}

impl GeometryScratch {
    pub fn clear(&mut self) {
        self.instances.clear();
        self.points.clear();
        self.points2.clear();
        self.scalars.clear();
    }
}

// Two points per pixel column keep each column's extrema.
pub(in crate::visuals) fn line_point_budget(width: f32) -> usize {
    (width.ceil().max(1.0) as usize).saturating_mul(2)
}

pub fn decimate_line(pts: &mut Vec<(f32, f32)>, max_points: usize) {
    debug_assert!(
        pts.iter()
            .all(|point| point.0.is_finite() && point.1.is_finite())
    );
    debug_assert!(pts.array_windows().all(|[a, b]| a.0 <= b.0));
    let len = pts.len();
    if max_points < 2 || len <= 2 {
        pts.truncate(max_points);
        return;
    }
    let kept = decimate_finite_ordered_line_in_place(&mut pts[1..len - 1], max_points - 2);
    pts[kept + 1] = pts[len - 1];
    pts.truncate(kept + 2);
}

fn decimate_finite_ordered_line_in_place(pts: &mut [(f32, f32)], max_points: usize) -> usize {
    if max_points < 2 || pts.len() <= 1 {
        return pts.len().min(max_points);
    }

    let last = pts[pts.len() - 1];
    let (x0, width) = (pts[0].0, last.0 - pts[0].0);
    let (buckets, bucket_scale, bucket_width) =
        crate::util::finite_positive(width).map_or((1, 0.0, 0.0), |width| {
            let buckets = (max_points / 2).min(width.ceil().max(1.0) as usize);
            (buckets, buckets as f32 / width, width / buckets as f32)
        });
    let (mut read, mut out, mut groups) = (0, 0, 0);

    while read < pts.len() {
        let start = read;
        let bucket = ((pts[start].0 - x0) * bucket_scale).clamp(0.0, (buckets - 1) as f32) as usize;
        groups += 1;
        let end_x = if groups < buckets {
            x0 + bucket_width * (bucket + 1) as f32
        } else {
            f32::INFINITY
        };
        read = start + 1;
        while read < pts.len() && pts[read].0 <= end_x {
            read += 1;
        }
        for point in column_extrema(&pts[start..read]) {
            if out == 0 || pts[out - 1] != point {
                pts[out] = point;
                out += 1;
            }
        }
    }
    out
}

fn column_extrema(column: &[(f32, f32)]) -> [(f32, f32); 2] {
    let (first, last) = (column[0], column[column.len() - 1]);
    if last.0 - first.0 <= 1.0 {
        let (mut min_y, mut max_y) = (first.1, first.1);
        for &(_, y) in &column[1..] {
            if y < min_y {
                min_y = y;
            }
            if y > max_y {
                max_y = y;
            }
        }
        let x = first.0.midpoint(last.0);
        return [(x, min_y), (x, max_y)];
    }
    let (mut mn, mut mx) = (0, 0);
    for (index, &(_, y)) in column.iter().enumerate().skip(1) {
        if y < column[mn].1 {
            mn = index;
        }
        if y > column[mx].1 {
            mx = index;
        }
    }
    [column[mn.min(mx)], column[mn.max(mx)]]
}

pub(in crate::visuals) fn create_buffer(
    device: &wgpu::Device,
    label: &'static str,
    size: wgpu::BufferAddress,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size,
        usage,
        mapped_at_creation: false,
    })
}

pub(in crate::visuals) fn begin_pass<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    target: &'a wgpu::TextureView,
    clip: Option<&Rectangle<u32>>,
    label: &'static str,
    load: wgpu::LoadOp<wgpu::Color>,
) -> wgpu::RenderPass<'a> {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            resolve_target: None,
            depth_slice: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    });
    if let Some(clip) = clip {
        pass.set_scissor_rect(clip.x, clip.y, clip.width.max(1), clip.height.max(1));
    }
    pass
}

pub(in crate::visuals) struct RenderPipelineSpec<'a> {
    pub(in crate::visuals) label: &'static str,
    pub(in crate::visuals) shader: &'a wgpu::ShaderModule,
    pub(in crate::visuals) vertex_entry: &'static str,
    pub(in crate::visuals) topology: wgpu::PrimitiveTopology,
    pub(in crate::visuals) fragment_entry: &'static str,
    pub(in crate::visuals) buffers: &'a [wgpu::VertexBufferLayout<'a>],
    pub(in crate::visuals) bind_group_layouts: &'a [&'a wgpu::BindGroupLayout],
    pub(in crate::visuals) blend: Option<wgpu::BlendState>,
    pub(in crate::visuals) write_mask: wgpu::ColorWrites,
}

pub(in crate::visuals) fn create_render_pipeline(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    spec: RenderPipelineSpec<'_>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(spec.label),
        layout: Some(
            &device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(spec.label),
                bind_group_layouts: spec.bind_group_layouts,
                push_constant_ranges: &[],
            }),
        ),
        vertex: wgpu::VertexState {
            module: spec.shader,
            entry_point: Some(spec.vertex_entry),
            buffers: spec.buffers,
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: spec.shader,
            entry_point: Some(spec.fragment_entry),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: spec.blend,
                write_mask: spec.write_mask,
            })],
            compilation_options: wgpu::PipelineCompilationOptions::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: spec.topology,
            ..Default::default()
        },
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

pub type GeometryFingerprint = [u64; 6];

pub fn pack_f32_pair(first: f32, second: f32) -> u64 {
    u64::from(first.to_bits()) << 32 | u64::from(second.to_bits())
}

pub fn bounds_fingerprint(revision: u64, bounds: Rectangle) -> GeometryFingerprint {
    [
        revision,
        pack_f32_pair(bounds.x, bounds.y),
        pack_f32_pair(bounds.width, bounds.height),
        0,
        0,
        0,
    ]
}

struct CachedInstance {
    buffer: wgpu::Buffer,
    instance_count: u32,
    fingerprint: Option<GeometryFingerprint>,
    last_used: u64,
}

pub struct SdfPipeline {
    pipeline: wgpu::RenderPipeline,
    instances: HashMap<u64, CachedInstance>,
    frame: u64,
    scratch: GeometryScratch,
}

impl SdfPipeline {
    // Builds and uploads the layer under `key`, unless it is cached under the same fingerprint.
    pub(in crate::visuals) fn prepare_layer(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &'static str,
        key: u64,
        fingerprint: Option<GeometryFingerprint>,
        build: impl FnOnce(&mut GeometryScratch),
    ) {
        if let Some(entry) = fingerprint.and_then(|_| self.instances.get_mut(&key))
            && entry.fingerprint == fingerprint
        {
            entry.last_used = self.frame;
            return;
        }
        self.scratch.clear();
        build(&mut self.scratch);

        let instances = &self.scratch.instances;
        let required = size_of::<SdfInstance>() as wgpu::BufferAddress
            * instances.len() as wgpu::BufferAddress;
        let target = required.max(1).next_power_of_two();
        let usage = wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST;
        let allocate = || create_buffer(device, label, target, usage);
        let entry = self.instances.entry(key).or_insert_with(|| CachedInstance {
            buffer: allocate(),
            instance_count: 0,
            fingerprint,
            last_used: self.frame,
        });
        entry.fingerprint = fingerprint;
        entry.last_used = self.frame;
        let capacity = entry.buffer.size();
        if target > capacity || (required > 0 && capacity > target.saturating_mul(4)) {
            entry.buffer = allocate();
        }
        entry.instance_count = instances.len() as u32;
        if !instances.is_empty() {
            queue.write_buffer(&entry.buffer, 0, bytemuck::cast_slice(instances));
        }
    }

    pub(in crate::visuals) fn draw_layers(&self, pass: &mut wgpu::RenderPass<'_>, keys: &[u64]) {
        let layers = keys.iter().filter_map(|key| self.instances.get(key));
        for (index, layer) in layers.filter(|layer| layer.instance_count > 0).enumerate() {
            if index == 0 {
                pass.set_pipeline(&self.pipeline);
            }
            pass.set_vertex_buffer(0, layer.buffer.slice(..));
            pass.draw(0..SDF_VERTICES_PER_INSTANCE, 0..layer.instance_count);
        }
    }
}

impl iced_wgpu::primitive::Pipeline for SdfPipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        const LABEL: &str = "Visual SDF pipeline";
        const ATTRS: [wgpu::VertexAttribute; 5] = wgpu::vertex_attr_array![
            0 => Float32x2, 1 => Float32x2, 2 => Float32x4, 3 => Float32x4, 4 => Float32x4
        ];
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/sdf.wgsl"));
        let pipeline = create_render_pipeline(
            device,
            format,
            RenderPipelineSpec {
                label: LABEL,
                shader: &shader,
                vertex_entry: "vs_main",
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                fragment_entry: "fs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: size_of::<SdfInstance>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &ATTRS,
                }],
                bind_group_layouts: &[],
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            },
        );
        Self {
            pipeline,
            instances: HashMap::new(),
            frame: 0,
            scratch: GeometryScratch::default(),
        }
    }

    // Runs after every draw, so caches of visuals that stopped drawing are freed too.
    fn trim(&mut self) {
        const RETAIN_DRAWS: u64 = 256;
        const PRUNE_INTERVAL: u64 = 64;
        self.frame = self.frame.wrapping_add(1).max(1);
        if self.frame.is_multiple_of(PRUNE_INTERVAL) {
            let oldest = self.frame.saturating_sub(RETAIN_DRAWS);
            self.instances.retain(|_, entry| entry.last_used >= oldest);
        }
    }
}

macro_rules! sdf_primitive {
    ($primitive:ty, $label:expr, |$self:ident| $key:expr, $fingerprint:expr $(,)?) => {
        $crate::visuals::render::common::sdf_primitive!(
            $primitive, $label,
            layers |$self, scratch| {
                ($key, $fingerprint) => {
                    $self.build_vertices(scratch);
                }
            }
        );
    };
    ($primitive:ty, $label:expr,
        layers |$self:ident, $scratch:ident| {
            $(($key:expr, $fingerprint:expr) => $build:block),+ $(,)?
        } $(,)?
    ) => {
        impl iced_wgpu::primitive::Primitive for $primitive {
            type Pipeline = $crate::visuals::render::common::SdfPipeline;

            fn prepare(
                &$self,
                pipeline: &mut Self::Pipeline,
                device: &wgpu::Device,
                queue: &wgpu::Queue,
                _bounds: &iced::Rectangle,
                _viewport: &iced::advanced::graphics::Viewport,
            ) {
                $(pipeline.prepare_layer(device, queue, $label, $key, $fingerprint, |$scratch| $build);)+
            }

            fn draw(
                &$self,
                pipeline: &Self::Pipeline,
                pass: &mut wgpu::RenderPass<'_>,
            ) -> bool {
                pipeline.draw_layers(pass, &[$($key),+]);
                true
            }
        }
    };
}

pub(in crate::visuals) use sdf_primitive;

#[cfg(test)]
pub(in crate::visuals) fn shader_module(source: &str) -> wgpu::naga::Module {
    use wgpu::naga::valid::{Capabilities, ValidationFlags, Validator};
    let module = wgpu::naga::front::wgsl::parse_str(source).expect("shader should parse");
    Validator::new(ValidationFlags::all(), Capabilities::all())
        .validate(&module)
        .expect("shader should validate");
    module
}

#[cfg(test)]
pub(in crate::visuals) fn shader_constant(
    module: &wgpu::naga::Module,
    name: &str,
) -> wgpu::naga::Literal {
    let named = |(_, constant): &(_, &wgpu::naga::Constant)| constant.name.as_deref() == Some(name);
    let (_, constant) = module.constants.iter().find(named).expect(name);
    match module.global_expressions[constant.init] {
        wgpu::naga::Expression::Literal(value) => value,
        ref other => panic!("{name} is not a literal: {other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quarter_turns_map_frame_onto_pane() {
        let bounds = Rectangle::new(Point::new(10.0, 20.0), Size::new(100.0, 50.0));
        let rect = Rectangle::new(bounds.position(), Size::new(4.0, 2.0));
        for (rotation, [x, y, width, height]) in [
            (0, [10.0, 20.0, 4.0, 2.0]),
            (1, [108.0, 20.0, 2.0, 4.0]),
            (2, [106.0, 68.0, 4.0, 2.0]),
            (-1, [10.0, 66.0, 2.0, 4.0]),
        ] {
            let turn = QuarterTurn::new(rotation);
            let expected = Rectangle::new(Point::new(x, y), Size::new(width, height));
            assert_eq!(
                turn.to_screen(bounds, rect),
                expected,
                "rotation={rotation}"
            );
            let point = Point::new(13.0, 21.0);
            let screen = turn.point_to_screen(bounds, point);
            assert_eq!(turn.to_frame(bounds, screen), point, "rotation={rotation}");
        }
        assert_eq!(QuarterTurn::new(3), QuarterTurn::new(-1));
        assert_eq!(QuarterTurn::new(i8::MIN), QuarterTurn::new(0));
    }

    #[test]
    fn sdf_shader_mirrors_the_primitive_tags() {
        use wgpu::naga::Literal::U32;
        let module = shader_module(include_str!("shaders/sdf.wgsl"));
        for (name, tag) in [
            ("BASELINE", SdfInstance::BASELINE),
            ("LINE", SdfInstance::LINE),
            ("RADIAL_DOT", SdfInstance::RADIAL_DOT),
            ("COLUMNS", SdfInstance::COLUMNS),
            ("TURN", SdfInstance::TURN),
        ] {
            assert_eq!(shader_constant(&module, name), U32(tag as u32), "{name}");
        }
    }

    #[test]
    fn decimate_line_advances_when_bucket_edge_rounds_below_point() {
        let mut points = [(667.6, 0.0), (3881.2603, 1.0)];
        let kept = decimate_finite_ordered_line_in_place(&mut points, 5507);
        assert_eq!(points[..kept], [(667.6, 0.0), (3881.2603, 1.0)]);
    }

    #[test]
    fn ordered_decimation_preserves_extrema_within_budget() {
        let mut points = Vec::from_fn(16_385, |i| (i as f32 * 0.125, (i as f32 * 0.017).sin()));
        let min = points.iter().map(|point| point.1).reduce(f32::min).unwrap();
        let max = points.iter().map(|point| point.1).reduce(f32::max).unwrap();

        let kept = decimate_finite_ordered_line_in_place(&mut points, 2_000);
        let points = &points[..kept];

        assert!(points.len() <= 2_000);
        assert!(points.array_windows().all(|[a, b]| a.0 <= b.0));
        assert!(points.iter().any(|point| point.1 == min));
        assert!(points.iter().any(|point| point.1 == max));

        for xs in [[1.0; 4], [-f32::MAX, -1.0, 1.0, f32::MAX]] {
            let mut points: Vec<_> = xs.into_iter().zip([0.0, -2.0, 3.0, 1.0]).collect();
            let kept = decimate_finite_ordered_line_in_place(&mut points, 2);
            assert_eq!(points[..kept], [(xs[1], -2.0), (xs[2], 3.0)]);
        }
    }

    #[test]
    fn ordered_decimation_honors_budget_at_rounded_bucket_edges() {
        let mut points: Vec<_> = (0..8)
            .map(|i| (0.1 + 1_000.3 * i as f32 / 7.0, (-1.0_f32).powi(i)))
            .collect();

        assert!(decimate_finite_ordered_line_in_place(&mut points, 6) <= 6);
    }

    #[test]
    fn filled_line_splits_fill_at_baseline_crossings() {
        let clip = ClipTransform::from_bounds(Rectangle::new(Point::ORIGIN, Size::new(8.0, 40.0)));
        let pts = [(0.0, 10.0), (4.0, 30.0), (6.0, 20.0), (8.0, 10.0)];
        let mut out = Vec::new();
        extend_filled_line(&mut out, &pts, 20.0, 1.0, [1.0; 4], [[0.0; 4]; 2], clip);
        let ends = [pts[0], (2.0, 20.0), pts[1], pts[2], pts[3]].map(|(x, y)| clip.to_clip(x, y));
        let fills: Vec<_> = out[..4].iter().map(|i| [i.p0, i.p1]).collect();
        assert_eq!(fills, ends.windows(2).collect::<Vec<_>>());
        // Fading to the baseline at full weight on both ends: y = 1 + weight at p1, z = at p0.
        assert!(
            out[..4]
                .iter()
                .all(|i| i.params[1] == 2.0 && i.params[2] == 1.0)
        );
        assert_eq!(out.len(), 4 + pts.len() - 1);
    }

    #[test]
    fn faded_fill_weights_each_end_of_a_segment() {
        let clip =
            ClipTransform::from_bounds(Rectangle::new(Point::ORIGIN, Size::new(100.0, 40.0)));
        // One long flat segment across the whole fade zone: its ends get their own weights.
        let pts = [(0.0, 10.0), (20.0, 10.0), (80.0, 10.0), (100.0, 10.0)];
        let mut out = Vec::new();
        extend_filled_line_faded(
            &mut out,
            &pts,
            30.0,
            1.0,
            [1.0; 4],
            [[1.0; 4]; 2],
            clip,
            0.4,
        );
        let weights: Vec<[f32; 2]> = out[..3]
            .iter()
            .map(|i| [i.params[2], i.params[1] - 1.0])
            .collect();
        assert_eq!(weights, [[0.0, 0.5], [0.5, 0.5], [0.5, 0.0]]);
    }
}
