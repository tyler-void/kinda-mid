// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler
// PannedSparks (docs/design/desk-deltas.md): the treble's soft sparks, one instanced quad each,
// drawn over the backdrop and under every curve. Each is a Gaussian disc, added to what is
// under it (light catching on the wax), its alpha set on the CPU (sin² over its life).

struct View {
    // width, height of the drawn area in physical pixels; z = physical pixels per logical one
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> view: View;

// The spark's colour: near-white, a touch of rosewater (Catppuccin's colour kept for sparks).
const COLOR: vec3<f32> = vec3<f32>(1.0, 0.98, 0.97);
// The quad reaches this many Gaussian widths from the centre, where the disc has faded to 1%.
const REACH: f32 = 3.0;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    // Offset from the spark's centre, in Gaussian widths.
    @location(0) offset: vec2<f32>,
    @location(1) alpha: f32,
};

// `spark`: centre (logical px from the area's top left), peak alpha, Gaussian width (logical px).
@vertex
fn vs_main(@builtin(vertex_index) vertex: u32, @location(0) spark: vec4<f32>) -> VertexOutput {
    let corner = vec2<f32>(f32(vertex % 2u), f32(vertex / 2u)) * 2.0 - 1.0;
    let size = max(view.size.xy, vec2<f32>(1.0));
    let p = (spark.xy + corner * REACH * spark.w) * view.size.z;
    var output: VertexOutput;
    output.position = vec4<f32>(p.x / size.x * 2.0 - 1.0, 1.0 - p.y / size.y * 2.0, 0.0, 1.0);
    output.offset = corner * REACH;
    output.alpha = spark.z;
    return output;
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let a = input.alpha * exp(-0.5 * dot(input.offset, input.offset));
    return vec4<f32>(COLOR * a, 0.0);
}
