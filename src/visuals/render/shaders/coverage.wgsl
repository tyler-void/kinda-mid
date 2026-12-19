// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

// The coverage of a path's segments, drawn with max blending so the target holds their union:
// red is the stroke's antialiased coverage, green the stroke blurred by a Gaussian (its halo).
// Positions are in texels from the target's top left.

struct Uniforms {
    // xy = target size in texels
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> uniforms: Uniforms;

struct Segment {
    @location(0) p0: vec2<f32>,
    @location(1) p1: vec2<f32>,
    // x = half width, y = halo sigma, z = weight (texels, texels, 0..1)
    @location(2) params: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) @interpolate(flat) p0: vec2<f32>,
    @location(1) @interpolate(flat) p1: vec2<f32>,
    @location(2) @interpolate(flat) params: vec4<f32>,
};

@vertex
fn vs_main(segment: Segment, @builtin(vertex_index) vertex: u32) -> VertexOutput {
    let along = f32(vertex / 2u) * 2.0 - 1.0;
    let side = f32(vertex % 2u) * 2.0 - 1.0;
    let delta = segment.p1 - segment.p0;
    let len = length(delta);
    var dir = vec2<f32>(1.0, 0.0);
    if len > 1e-6 {
        dir = delta / len;
    }
    let normal = vec2<f32>(-dir.y, dir.x);
    // The capsule, its halo and a texel of antialiasing.
    let reach = segment.params.x + 3.0 * segment.params.y + 1.0;
    let end = select(segment.p0, segment.p1, along > 0.0);
    let texel = end + dir * along * reach + normal * side * reach;
    let size = max(uniforms.size.xy, vec2<f32>(1.0));
    var output: VertexOutput;
    output.position = vec4<f32>(texel.x / size.x * 2.0 - 1.0, 1.0 - texel.y / size.y * 2.0, 0.0, 1.0);
    output.p0 = segment.p0;
    output.p1 = segment.p1;
    output.params = segment.params;
    return output;
}

// Abramowitz and Stegun 7.1.26 (error under 1.5e-7).
fn erf(x: f32) -> f32 {
    let t = 1.0 / (1.0 + 0.3275911 * abs(x));
    let poly = ((((1.061405429 * t - 1.453152027) * t + 1.421413741) * t - 0.284496736) * t
        + 0.254829592) * t;
    return sign(x) * (1.0 - poly * exp(-x * x));
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let p = input.position.xy;
    let delta = input.p1 - input.p0;
    let t = clamp(dot(p - input.p0, delta) / max(dot(delta, delta), 1e-12), 0.0, 1.0);
    let d = distance(p, input.p0 + delta * t);
    let half_width = input.params.x;
    let sigma = input.params.y;
    let weight = input.params.z;
    let stroke = clamp(half_width - d + 0.5, 0.0, 1.0);
    // A stroke of width 2 * half_width blurred across its width.
    var halo = stroke;
    if sigma > 1e-3 {
        let k = 1.0 / (sigma * sqrt(2.0));
        halo = 0.5 * (erf((half_width - d) * k) + erf((half_width + d) * k));
    }
    return vec4<f32>(stroke * weight, clamp(halo, 0.0, 1.0) * weight, 0.0, 0.0);
}
