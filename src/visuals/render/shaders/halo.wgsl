// SPDX-License-Identifier: GPL-3.0-or-later
// The Halo backdrop: five soft lights drifting over a deep ground, under a fixed grain.
// Light paths follow the owner's daily-drip Halo (radius in % of the longer side, start and
// drift in % of the width and height, scale reached at the far end of the drift, period in s).

struct Halo {
    ground: vec4<f32>,
    // rgb and peak alpha of each light
    lights: array<vec4<f32>, 5>,
    // time (s), bass energy (0..1), brightness (0..1), grain strength (0..1)
    motion: vec4<f32>,
    // width, height of the drawn area in physical pixels
    size: vec4<f32>,
};

@group(0) @binding(0) var<uniform> halo: Halo;

// radius, x, y, dx, dy, scale, period
const PATHS = array<array<f32, 7>, 5>(
    array<f32, 7>(29.0, 47.0, -0.5, 14.0, 12.0, 1.12, 18.0),
    array<f32, 7>(26.0, 104.0, 22.0, -18.0, 18.0, 0.92, 22.9),
    array<f32, 7>(22.0, 62.0, 52.0, -14.0, -10.0, 1.18, 14.9),
    array<f32, 7>(33.0, 37.0, 108.0, 22.0, -16.0, 0.94, 20.2),
    array<f32, 7>(11.0, 86.0, 86.0, -26.0, -22.0, 1.2, 16.4),
);

const TAU: f32 = 6.2831853;
// How much the bass swells the lights' radius and brightness.
const BASS_GROWTH: f32 = 0.22;
const BASS_LIFT: f32 = 0.55;

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

// A quad over the primitive's bounds, which are the pass's viewport.
@vertex
fn vs_main(@builtin(vertex_index) vertex: u32) -> VertexOutput {
    let corner = vec2<f32>(f32(vertex % 2u), f32(vertex / 2u));
    var output: VertexOutput;
    output.position = vec4<f32>(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
    output.uv = corner;
    return output;
}

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

@fragment
fn fs_main(input: VertexOutput) -> @location(0) vec4<f32> {
    let size = max(halo.size.xy, vec2<f32>(1.0));
    let p = input.uv * size;
    let vmax = max(size.x, size.y) / 100.0;
    let time = halo.motion.x;
    let energy = clamp(halo.motion.y, 0.0, 1.0);
    let brightness = clamp(halo.motion.z, 0.0, 1.0) * (1.0 + BASS_LIFT * energy);

    var color = halo.ground.rgb;
    for (var i = 0u; i < 5u; i++) {
        let path = PATHS[i];
        // Back and forth along the drift, easing in and out at each end.
        let k = (1.0 - cos(TAU * time / (path[6] * 2.0))) * 0.5;
        let center = vec2<f32>(path[1] + path[3] * k, path[2] + path[4] * k) * size / 100.0;
        let radius = path[0] * vmax * (1.0 + (path[5] - 1.0) * k) * (1.0 + BASS_GROWTH * energy);
        let falloff = clamp(1.0 - distance(p, center) / max(radius, 1.0), 0.0, 1.0);
        let light = halo.lights[i];
        color = mix(color, light.rgb, clamp(light.a * falloff * brightness, 0.0, 1.0));
    }

    // Fixed white specks, like the page's grain: pixel-locked so it never crawls.
    let speck = clamp(hash(floor(input.position.xy)) * 1.8 - 0.75, 0.0, 1.0);
    color = mix(color, vec3<f32>(1.0), speck * halo.motion.w);
    return vec4<f32>(color, 1.0);
}
