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
    // width, height of the drawn area in physical pixels; z = 1 for the lava lamp
    size: vec4<f32>,
    // mid (voices) and treble envelopes, 0..1
    voices: vec4<f32>,
    // string and mote colours, cold to hot
    contours: array<vec4<f32>, 4>,
    // the strings' points: 16 per string, low mids first, each its bend in units of the reach
    strings: array<vec4<f32>, 32>,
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

// The lava lamp's blobs: x (% of width), period (s), phase, visible radius (% of the shorter
// side), sideways wobble (same unit), light index. Periods are long: wax moves slowly.
const BLOBS = array<array<f32, 6>, 7>(
    array<f32, 6>(12.0, 27.0, 0.0, 15.0, 6.0, 0.0),
    array<f32, 6>(27.0, 33.0, 2.1, 19.0, 8.0, 1.0),
    array<f32, 6>(41.0, 23.0, 4.4, 13.0, 5.0, 3.0),
    array<f32, 6>(55.0, 30.0, 1.2, 21.0, 9.0, 2.0),
    array<f32, 6>(68.0, 25.0, 3.3, 14.0, 6.0, 1.0),
    array<f32, 6>(81.0, 35.0, 5.2, 18.0, 7.0, 3.0),
    array<f32, 6>(93.0, 21.0, 0.7, 10.0, 4.0, 4.0),
);
// Each blob's field (1 - d²/R²)² reaches R; the surface sits where the summed field is 0.5,
// which an isolated blob crosses at 0.54 R. Two blobs neck and merge once closer than 1.41 R.
const SURFACE: f32 = 0.5;
const REACH: f32 = 1.85;
const WAX: f32 = 0.5;
// How much a full bass level swells the wax: blobs grow into each other on the kick.
const LAVA_GROWTH: f32 = 0.55;

// The mids' strings: taut hairlines, each a little spectrum of its own slice of the mids (low
// mids on the bottom string). Every point is a damped spring on the CPU, so it leaps and springs
// back. Reach is how high a point at full level rises, as a share of the height.
const STRING_COUNT: u32 = 8u;
const STRING_POINTS: u32 = 16u;
const STRING_REACH: f32 = 0.05;
const STRING_ALPHA: f32 = 0.07;
const STRING_ALPHA_BENT: f32 = 0.22;

// The treble's motes: small soft dots rising at a steady pace in two depths; more of them fade
// in, and they twinkle, as the treble rises.
const MOTE_CELL: f32 = 5.5; // % of the shorter side per cell
const MOTE_ALPHA: f32 = 0.95;
const PI: f32 = 3.14159265; // 1 / 0.54: an isolated blob shows the table's radius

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
    if (halo.size.z > 0.5) {
        color = lava(p, size, time, energy, brightness);
    } else {
        color = lights(p, size, vmax, time, energy, brightness);
    }
    color += strings(p, size);
    color += motes(p, size, time);

    // Fixed white specks, like the page's grain: pixel-locked so it never crawls.
    let speck = clamp(hash(floor(input.position.xy)) * 1.8 - 0.75, 0.0, 1.0);
    color = mix(color, vec3<f32>(1.0), speck * halo.motion.w);
    return vec4<f32>(color, 1.0);
}

fn contour_color(t: f32) -> vec3<f32> {
    let c = clamp(t, 0.0, 1.0) * 3.0;
    let i = min(u32(c), 2u);
    return mix(halo.contours[i].rgb, halo.contours[i + 1u].rgb, c - f32(i));
}

fn string_point(string: u32, point: u32) -> f32 {
    let k = string * STRING_POINTS + point;
    return halo.strings[k / 4u][k % 4u];
}

// A string's height at `u` (0..1 across), smoothly between its points, pinned at both ends.
fn string_bend(string: u32, u: f32) -> f32 {
    let at = clamp(u, 0.0, 1.0) * f32(STRING_POINTS - 1u);
    let i = min(u32(at), STRING_POINTS - 2u);
    let f = at - f32(i);
    let bend = mix(string_point(string, i), string_point(string, i + 1u), f * f * (3.0 - 2.0 * f));
    let pin = smoothstep(0.0, 0.05, u) * (1.0 - smoothstep(0.95, 1.0, u));
    return bend * pin;
}

// Hairline strings across the window, added over the lights and under the grain.
fn strings(p: vec2<f32>, size: vec2<f32>) -> vec3<f32> {
    var color = vec3<f32>(0.0);
    let u = p.x / size.x;
    for (var i = 0u; i < STRING_COUNT; i++) {
        let rest = size.y * (f32(i) + 1.0) / f32(STRING_COUNT + 1u);
        // The top string plays the highest slice, the bottom one the lowest.
        let bend = string_bend(STRING_COUNT - 1u - i, u);
        let y = rest - bend * STRING_REACH * size.y;
        let offset = p.y - y;
        let distance_px = abs(offset) / max(fwidth(offset), 1e-3);
        let line = 1.0 - clamp(distance_px - 0.4, 0.0, 1.0);
        let alpha = STRING_ALPHA + STRING_ALPHA_BENT * clamp(abs(bend), 0.0, 1.0);
        color += contour_color(f32(i) / f32(STRING_COUNT - 1u)) * line * alpha;
    }
    return color;
}

// Rising motes: one per grid cell at a hashed spot, the grid scrolling upward.
fn motes(p: vec2<f32>, size: vec2<f32>, time: f32) -> vec3<f32> {
    let treble = clamp(halo.voices.y, 0.0, 1.0);
    var color = vec3<f32>(0.0);
    for (var layer = 0u; layer < 2u; layer++) {
        let depth = f32(layer);
        let cell = min(size.x, size.y) * MOTE_CELL / 100.0 * (1.0 + 0.7 * depth);
        let q = vec2<f32>(p.x + depth * 0.37 * cell, p.y + time * cell * (0.22 + 0.1 * depth));
        let id = floor(q / cell) + vec2<f32>(depth * 41.0, 0.0);
        let seed = hash(id);
        let seed2 = hash(id * 1.73 + vec2<f32>(3.1, 7.7));
        var spot = vec2<f32>(0.2 + 0.6 * seed2, 0.2 + 0.6 * seed);
        spot.x += 0.12 * sin(time * 0.6 + seed * TAU);
        let distance_px = length((fract(q / cell) - spot) * cell);
        let radius = 1.0 + 1.4 * seed2 + 0.8 * depth;
        let dot = 1.0 - smoothstep(radius - 0.6, radius + 0.8, distance_px);
        let bloom = exp(-distance_px * distance_px / (radius * radius * 12.0)) * 0.5;
        // Each mote fades in at its own treble level, so more appear as the treble rises.
        let present = smoothstep(seed - 0.12, seed + 0.12, treble * 1.15);
        let twinkle = 0.65 + 0.35 * sin(time * (2.0 + 3.0 * seed2) + seed * TAU);
        // Each mote takes one of the house colours: the five lights or lavender.
        let pick = u32(seed2 * 6.0);
        let tint = select(halo.lights[min(pick, 4u)].rgb, halo.contours[1].rgb, pick >= 5u);
        color += tint * (dot + bloom) * present * twinkle * MOTE_ALPHA / (1.0 + depth);
    }
    return color;
}

fn lights(p: vec2<f32>, size: vec2<f32>, vmax: f32, time: f32, energy: f32, brightness: f32) -> vec3<f32> {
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
    return color;
}

// Metaballs rising and sinking like wax: the summed field gives one surface, so blobs that
// drift close stretch into each other and pinch apart again. The bass swells them.
fn lava(p: vec2<f32>, size: vec2<f32>, time: f32, energy: f32, brightness: f32) -> vec3<f32> {
    let unit = min(size.x, size.y) / 100.0;
    var field = 0.0;
    var tint = vec3<f32>(0.0);
    var alpha = 0.0;
    for (var i = 0u; i < 7u; i++) {
        let blob = BLOBS[i];
        let phase = TAU * time / blob[1] + blob[2];
        // Overshoots both edges a little, so blobs sometimes sink out of view and return.
        let center = vec2<f32>(
            size.x * blob[0] / 100.0 + sin(phase * 0.61) * blob[4] * unit,
            size.y * (0.5 + 0.62 * sin(phase)),
        );
        let reach = blob[3] * unit * REACH * (1.0 + LAVA_GROWTH * energy);
        let q = clamp(1.0 - dot(p - center, p - center) / (reach * reach), 0.0, 1.0);
        let weight = q * q;
        field += weight;
        let light = halo.lights[u32(blob[5])];
        tint += weight * light.rgb;
        alpha += weight * light.a;
    }
    tint /= max(field, 1e-4);
    alpha /= max(field, 1e-4);
    // A crisp but antialiased surface, a lighter rim just inside it, and a soft glow outside.
    let edge = max(fwidth(field), 0.02);
    let body = smoothstep(SURFACE - edge, SURFACE + edge, field);
    let rim = body * (1.0 - smoothstep(SURFACE, SURFACE + 0.18, field));
    let glow = clamp(field / SURFACE, 0.0, 1.0);
    var color = halo.ground.rgb;
    // Half as opaque as a Halo light's centre (its light's alpha x brightness): the wax is a
    // background the curves read over.
    let opacity = alpha * brightness * WAX;
    color = mix(color, tint, glow * glow * 0.35 * opacity);
    color = mix(color, tint, body * opacity);
    return color + tint * rim * 0.12 * opacity;
}
