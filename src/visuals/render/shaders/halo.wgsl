// SPDX-License-Identifier: GPL-3.0-or-later
// The Halo backdrop: five soft lights drifting over a deep ground. The film grain is drawn
// over every layer by grain.wgsl; only the treble's glints live here, on the lit surfaces.
// Light paths follow the owner's daily-drip Halo (radius in % of the longer side, start and
// drift in % of the width and height, scale reached at the far end of the drift, period in s).

struct Halo {
    ground: vec4<f32>,
    // rgb and peak alpha of each light
    lights: array<vec4<f32>, 5>,
    // time (s), bass energy (0..1), brightness (0..1), how the treble shows: 0 glints (0.1),
    // 1 soft sparks (drawn by sparks.wgsl), 2 lacquer (the wax's gloss)
    motion: vec4<f32>,
    // width, height of the drawn area in physical pixels; z = 1 for the lava lamp
    size: vec4<f32>,
    // mid (voices) and treble envelopes, 0..1; z = how glossy the wax is (lacquer, 0..1, eased per
    // section on the CPU)
    voices: vec4<f32>,
    // string and mote colours, cold to hot
    contours: array<vec4<f32>, 4>,
    // the mids in fine detail (128 points, 250 Hz-4 kHz, on springs), 0..~1.6
    strings: array<vec4<f32>, 32>,
    // the mouth: x = how open the jaw is (0..1), y = lip spread (-1 round .. 1 wide)
    mouth: vec4<f32>,
    // where the mouth sits: top and bottom row (share of the height), width and centre x (share
    // of the width); 0.1's stacked layout or the open floor's (docs/design/desk-deltas.md, Layout)
    mouth_geometry: vec4<f32>,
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
const REACH: f32 = 1.85; // 1 / 0.54: an isolated blob shows the table's radius
// The wax's opacity: a quiet ground the curves read over, with crust showing between blobs.
const WAX: f32 = 0.38;
// How much a full bass level swells the wax: blobs grow into each other on the kick.
const LAVA_GROWTH: f32 = 0.55;

// The mids' mouth: ridgelines (stacked profiles, each hiding the ones behind it) across which a
// pair of lips rises. Rows run back (top) to front (bottom) with a little perspective.
const MOUTH_ROWS: u32 = 44u;
const PERSPECTIVE: f32 = 1.35;
// How far the lips rise, as a share of the height.
const LIP_HEIGHT: f32 = 0.085;
// Soft, thick, faint strokes (a Gaussian profile this share of the height wide, about 1.3 px
// at 1440), so the mouth reads as a texture under the spectrum's crisp line, never a rival.
const STROKE: f32 = 0.0009;
const RIDGE_ALPHA: f32 = 0.045;
const LIP_ALPHA: f32 = 0.16;
// The treble only lights surfaces: a few specks on the wax (or the lights) catch it for a
// moment, and the wax's rim gets a sheen. Never on the bare ground.
const SPARKLE_SHARE: f32 = 0.015;
const SPARKLE_ALPHA: f32 = 0.35;

// Lacquer (desk delta 10, son mai): the treble sets how glossy the wax is. The wax is read as a
// height, sqrt(field - SURFACE) (offset so its edge stays finite), its slope taken from a
// smoother copy of the field so blob joins do not crease, and lit by one fixed key light from the
// top left (invented for looks).
// Gloss 0 is 0.1's matte wax; as it rises the highlight tightens from a broad satin sheen to a
// small bright lacquer spot, and a faint clear coat catches the light at grazing angles. The
// highlight is pinned to the light, so it moves only as the wax moves; its peak is capped and
// rosewater, never white, so it reads as gloss and never hides the curves over the wax.
const LACQUER_RELIEF: f32 = 0.28;
const LACQUER_EDGE: f32 = 0.02;
const KEY_LIGHT: vec3<f32> = vec3<f32>(-0.45, -0.55, 0.70);
const LACQUER_SHINE: vec2<f32> = vec2<f32>(6.0, 160.0);
const LACQUER_PEAK: f32 = 0.55;
const CLEAR_COAT: f32 = 0.12;
const ROSEWATER: vec3<f32> = vec3<f32>(0.961, 0.878, 0.863);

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

// How much lit surface (wax body, or the lights' glow) is under this pixel, 0..1: where the
// treble's glints may show. Set by `lava` or `lights`.
var<private> surface: f32 = 0.0;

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
    color += mouth_lines(p, size);

    // With treble, a few specks on the lit surfaces catch the light for a moment, like dust in a
    // sunbeam; the bare ground between them stays still.
    // (With soft sparks they are drawn by sparks.wgsl instead, over this pass.)
    if (halo.motion.w < 0.5) {
        let pixel = floor(input.position.xy);
        let treble = clamp(halo.voices.y, 0.0, 1.0);
        let glint = step(1.0 - SPARKLE_SHARE * treble, hash(pixel * 0.731 + floor(time * 9.0)));
        color = mix(color, vec3<f32>(1.0), glint * SPARKLE_ALPHA * treble * surface);
    }
    return vec4<f32>(color, 1.0);
}

fn contour_color(t: f32) -> vec3<f32> {
    let c = clamp(t, 0.0, 1.0) * 3.0;
    let i = min(u32(c), 2u);
    return mix(halo.contours[i].rgb, halo.contours[i + 1u].rgb, c - f32(i));
}

fn detail_at(x: f32) -> f32 {
    let at = clamp(x, 0.0, 1.0) * 127.0;
    let i = min(u32(at), 126u);
    let f = at - f32(i);
    let a = halo.strings[i / 4u][i % 4u];
    let b = halo.strings[(i + 1u) / 4u][(i + 1u) % 4u];
    return mix(a, b, f * f * (3.0 - 2.0 * f));
}

fn row_y(row: f32, size: vec2<f32>) -> f32 {
    let depth = row / f32(MOUTH_ROWS - 1u);
    let g = halo.mouth_geometry;
    return size.y * (g.x + (g.y - g.x) * pow(depth, PERSPECTIVE));
}

fn row_at(y: f32, size: vec2<f32>) -> f32 {
    let g = halo.mouth_geometry;
    let depth = clamp((y / size.y - g.x) / (g.y - g.x), 0.0, 1.0);
    return pow(depth, 1.0 / PERSPECTIVE) * f32(MOUTH_ROWS - 1u);
}

// The lips' height at `u` across (-1..1) and `r` in depth (-1 back .. 1 front), about 0..1.2:
// an upper lip with a cupid's bow and a fuller lower lip, meeting at the corners. The jaw opens
// the gap between them; spreading widens and thins the mouth, rounding narrows it.
fn lip_height(u: f32, r: f32) -> f32 {
    let open = clamp(halo.mouth.x, 0.0, 1.2);
    let spread = clamp(halo.mouth.y, -1.0, 1.0);
    let half_width = 0.44 * (1.0 + 0.3 * spread) * (1.0 - 0.12 * open);
    let t = u / half_width;
    if (abs(t) >= 1.0) {
        return 0.0;
    }
    let taper = sqrt(1.0 - t * t);
    let center = 0.12;
    let gap = (0.03 + 0.22 * open) * taper * (1.0 - 0.35 * max(spread, 0.0));
    let bow = 0.045 * exp(-(t / 0.16) * (t / 0.16))
        - 0.03 * exp(-((abs(t) - 0.27) / 0.12) * ((abs(t) - 0.27) / 0.12));
    let upper = center - gap - 0.085 * taper + bow;
    let lower = center + gap + 0.1 * taper;
    let upper_k = (r - upper) / (0.045 + 0.04 * taper);
    let lower_k = (r - lower) / (0.05 + 0.05 * taper);
    let lips = exp(-upper_k * upper_k) + 1.15 * exp(-lower_k * lower_k);
    let inside = (1.0 - smoothstep(gap * 0.6, gap, abs(r - center))) * open;
    return lips * pow(taper, 0.6) - 0.6 * inside * taper;
}

// Hairline ridgelines, nearest first: a row shows only above every nearer row's curve.
fn mouth_lines(p: vec2<f32>, size: vec2<f32>) -> vec3<f32> {
    let lip_px = LIP_HEIGHT * size.y;
    // Only rows whose curve can reach this pixel matter; farther-front rows stay below it.
    let sigma = max(STROKE * size.y, 0.8);
    let first = u32(floor(row_at(p.y - 3.0 * sigma, size)));
    let last = min(u32(ceil(row_at(p.y + lip_px * 1.7, size))), MOUTH_ROWS - 1u);
    var horizon = 1e9;
    var color = vec3<f32>(0.0);
    for (var n = 0u; n <= last - first; n++) {
        let row = last - n;
        let depth = f32(row) / f32(MOUTH_ROWS - 1u);
        let half_px = size.x * halo.mouth_geometry.z * 0.5 * (0.72 + 0.28 * depth);
        let u = (p.x - size.x * halo.mouth_geometry.w) / half_px;
        let edge = 1.0 - smoothstep(0.85, 1.0, abs(u));
        if (edge <= 0.0) {
            continue;
        }
        let lips = lip_height(u, depth * 2.0 - 1.0);
        // The voice's fine detail trembles along every row, most on the lips.
        let ripple = detail_at(u * 0.5 + 0.5) * 0.12 * (0.35 + 0.65 * clamp(lips, 0.0, 1.0));
        let height = lips + ripple;
        let curve = row_y(f32(row), size) - height * lip_px * (0.75 + 0.25 * depth);
        if (p.y < horizon - 0.5) {
            let offset = (p.y - curve) / sigma;
            let line = exp(-0.5 * offset * offset);
            let lip = clamp(height, 0.0, 1.0);
            // Muted ink on the plain rows, lavender on the lips: a cool voice under the pink line.
            let tint = mix(halo.contours[0].rgb, halo.contours[1].rgb, lip);
            color += tint * line * (RIDGE_ALPHA + LIP_ALPHA * lip) * edge;
        }
        horizon = min(horizon, curve);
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
        let cover = clamp(light.a * falloff * brightness, 0.0, 1.0);
        color = mix(color, light.rgb, cover);
        surface = max(surface, smoothstep(0.05, 0.25, cover));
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
    // For the lacquer's normals: the gradient of a smoother copy of the field, sum q^3. The
    // field's own gradient (of q^2) bends sharply where a blob's reach ends, and a highlight would
    // show each such bend as a crease; q^3's gradient fades to nothing there.
    var gradient = vec2<f32>(0.0);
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
        gradient += -6.0 * q * q * (p - center) / (reach * reach);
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
    surface = body;
    var color = halo.ground.rgb;
    // Half as opaque as a Halo light's centre (its light's alpha x brightness): the wax is a
    // background the curves read over.
    let opacity = alpha * brightness * WAX;
    color = mix(color, tint, glow * glow * 0.35 * opacity);
    color = mix(color, tint, body * opacity);
    // The treble puts a sheen on the wax's rim, as light on a glossy surface; with lacquer the
    // wax's gloss carries the treble instead, so the rim keeps only 0.1's resting sheen.
    let lacquer = halo.motion.w > 1.5;
    let treble_sheen = select(0.6 * clamp(halo.voices.y, 0.0, 1.0), 0.0, lacquer);
    color += tint * rim * (0.12 + treble_sheen) * opacity;
    if (lacquer) {
        color = lacquer_gloss(color, size, field, gradient, body);
    }
    return color;
}

// The wax's gloss over `color`: a key-light highlight and a clear coat, by how glossy it is.
fn lacquer_gloss(color: vec3<f32>, size: vec2<f32>, field: f32, gradient: vec2<f32>, body: f32) -> vec3<f32> {
    let gloss = clamp(halo.voices.z, 0.0, 1.0);
    if (gloss < 0.001 || body < 0.001) {
        return color;
    }
    // The height sqrt(field - SURFACE) and its slope; relief in px (a share of the shorter side).
    let rise = sqrt(max(field - SURFACE, 0.0) + LACQUER_EDGE);
    let slope = gradient / (2.0 * rise) * LACQUER_RELIEF * min(size.x, size.y);
    // Screen y runs down; the surface faces the viewer (z).
    let normal = normalize(vec3<f32>(-slope.x, -slope.y, 1.0));
    let light = normalize(KEY_LIGHT);
    let half_way = normalize(light + vec3<f32>(0.0, 0.0, 1.0));
    let shine = mix(LACQUER_SHINE.x, LACQUER_SHINE.y, gloss * gloss);
    let highlight = pow(max(dot(normal, half_way), 0.0), shine) * gloss;
    let coat = pow(1.0 - clamp(normal.z, 0.0, 1.0), 5.0) * CLEAR_COAT * gloss;
    return mix(color, ROSEWATER, min(highlight + coat, LACQUER_PEAK) * body);
}
