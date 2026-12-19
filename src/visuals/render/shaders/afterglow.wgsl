// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

// Afterglow: the spectrum line's last few seconds, kept in an exposure buffer at a third of
// the view's resolution. Each frame `fs_advect` writes the buffer anew from the last one,
// moved up and sideways, faded and resampled (two half copies 0.3 texel apart, so it diffuses
// like smoke), with the current line's coverage deposited over it: pink, over a mauve halo.
// `fs_composite` then screens the buffer over the frame, under the spectrum's fill and line,
// fading it out toward the spectrum's floor. Colours are premultiplied.

// The fade toward the floor, in reference pixels: full 140 above the floor, gone 10 below it.
const FADE_ABOVE: f32 = 140.0;
const FADE_BELOW: f32 = 10.0;

struct Advect {
    // xy = how far the content moves this frame (texels; y < 0 is up), z = what each of the two
    // half copies keeps (0.5 times the fade), w = the copies' offset either side (texels)
    motion: vec4<f32>,
    // x = the stroke's alpha this frame, y = its halo's
    deposit: vec4<f32>,
    stroke: vec4<f32>,
    halo: vec4<f32>,
};

struct Composite {
    // x = clockwise quarter turns, y = strength
    params: vec4<f32>,
    // x = the floor's y, y = one reference pixel, z = the frame's height (logical pixels)
    fade: vec4<f32>,
};

@group(0) @binding(0) var<uniform> advect: Advect;
@group(0) @binding(1) var exposure: texture_2d<f32>;
@group(0) @binding(2) var coverage: texture_2d<f32>;
@group(0) @binding(3) var bilinear: sampler;

@group(0) @binding(4) var<uniform> composite: Composite;

@vertex
fn vs_fill(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(vertex % 2u), f32(vertex / 2u));
    return vec4<f32>(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
}

// The last frame's buffer at `texel`, transparent past its edges: nothing rises in from below
// or drifts in from the sides.
fn previous(texel: vec2<f32>, size: vec2<f32>) -> vec4<f32> {
    if any(texel < vec2<f32>(0.0)) || any(texel > size) {
        return vec4<f32>(0.0);
    }
    return textureSampleLevel(exposure, bilinear, texel / size, 0.0);
}

@fragment
fn fs_advect(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<f32>(textureDimensions(exposure));
    let source = position.xy - advect.motion.xy;
    let spread = vec2<f32>(advect.motion.w, 0.0);
    // Drawn one over the other, as two half-strength copies of a canvas would be.
    let first = previous(source + spread, size) * advect.motion.z;
    let second = previous(source - spread, size) * advect.motion.z;
    let kept = second + first * (1.0 - second.a);
    let cover = textureLoad(coverage, vec2<i32>(position.xy), 0).rg;
    let halo = advect.deposit.y * cover.y;
    let stroke = advect.deposit.x * cover.x;
    let under = vec4<f32>(advect.halo.rgb * halo, halo) + kept * (1.0 - halo);
    return vec4<f32>(advect.stroke.rgb * stroke, stroke) + under * (1.0 - stroke);
}

struct CompositeOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_composite(@builtin(vertex_index) vertex: u32) -> CompositeOutput {
    let corner = vec2<f32>(f32(vertex % 2u), f32(vertex / 2u));
    var position = vec2<f32>(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0);
    // The buffer lies in the spectrum's unturned frame; turn it as the spectrum's own
    // geometry is turned.
    switch u32(composite.params.x) % 4u {
        case 1u: { position = vec2<f32>(position.y, -position.x); }
        case 2u: { position = -position; }
        case 3u: { position = vec2<f32>(-position.y, position.x); }
        default: {}
    }
    var output: CompositeOutput;
    output.position = vec4<f32>(position, 0.0, 1.0);
    output.uv = corner;
    return output;
}

@fragment
fn fs_composite(input: CompositeOutput) -> @location(0) vec4<f32> {
    let unit = max(composite.fade.y, 1e-4);
    let y = input.uv.y * composite.fade.z;
    let fade = clamp((composite.fade.x + FADE_BELOW * unit - y) / ((FADE_ABOVE + FADE_BELOW) * unit), 0.0, 1.0);
    return textureSample(exposure, bilinear, input.uv) * composite.params.y * fade;
}
