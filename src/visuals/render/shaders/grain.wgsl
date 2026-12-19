// SPDX-License-Identifier: GPL-3.0-or-later
// Film grain over the whole main window: fixed white specks, pixel-locked so they never crawl,
// drawn last so they lie over every layer (the backdrop, the curves and their labels) alike,
// as grain on a print does. Premultiplied alpha.

struct Grain {
    // x = strength (0..1)
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> grain: Grain;

@vertex
fn vs_main(@builtin(vertex_index) vertex: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32(vertex % 2u), f32(vertex / 2u));
    return vec4<f32>(corner.x * 2.0 - 1.0, 1.0 - corner.y * 2.0, 0.0, 1.0);
}

// The same hash the backdrop used for its grain, so the specks keep their places.
fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x);
}

@fragment
fn fs_main(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let speck = clamp(hash(floor(position.xy)) * 1.8 - 0.75, 0.0, 1.0);
    let alpha = speck * grain.params.x;
    return vec4<f32>(alpha, alpha, alpha, alpha);
}
