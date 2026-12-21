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
    // 1 soft sparks (drawn by sparks.wgsl), 2 the Rosensweig pool (open floor only)
    motion: vec4<f32>,
    // width, height of the drawn area in physical pixels; z = 1 for the lava lamp, w = 1 on the
    // open floor
    size: vec4<f32>,
    // mid (voices) and treble envelopes, 0..1; the Rosensweig field (0..1, gated and slowly
    // eased on the CPU) and the treble's pan (-1 left .. 1 right)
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

// Rosensweig (desk delta 10): a ferrofluid pool along the open floor's bottom edge, whose
// surface stands up in spikes past a critical field (src/visuals/rosensweig.rs gates and eases
// the field, and keeps these geometry constants equal to its own). A still place for the
// treble: the lattice is fixed, only the spikes' height and sharpness change.
// Spacing and heights as shares of the window's height; the front row's crests at whole
// spacings, the back row half a spacing over, higher on screen, shorter and darker (a hex
// lattice seen at a low angle). The pool parts around the stereometer's dome and tapers out at
// the window's edges; the spikes' tips stay under the scope's lane.
const POOL_SPACING: f32 = 0.03;
const POOL_HEIGHT: f32 = 3.0;
const POOL_SHARPENING: f32 = 3.5;
const POOL_DEPTH: f32 = 0.035;
const POOL_BACK_LIFT: f32 = 0.3;
const POOL_BACK_SCALE: f32 = 0.6;
const POOL_DOME: f32 = 0.22916667;
const POOL_DOME_PARTING: f32 = 0.034722222;
const POOL_EDGE: f32 = 0.05;
const POOL_STEREO: f32 = 0.5;
// The fluid: ink (the ground darkened), the back row darker; a lavender sheen on the lit
// (left) flank of each front spike, and no outline: glossy fluid, not a second line.
const POOL_INK: f32 = 0.55;
const POOL_BACK_INK: f32 = 0.4;
const POOL_ALPHA: f32 = 0.92;
const POOL_SHEEN: f32 = 0.35;
const LAVENDER: vec3<f32> = vec3<f32>(0.706, 0.745, 0.996);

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
    // The pool covers only the bottom: above its highest possible tip, nothing to draw.
    let pool_reach = (POOL_DEPTH + (POOL_BACK_LIFT + POOL_HEIGHT) * POOL_SPACING) * size.y + 2.0;
    if (halo.motion.w > 1.5 && halo.size.w > 0.5 && p.y > size.y - pool_reach) {
        color = pool(p, size, color);
    }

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
    surface = body;
    var color = halo.ground.rgb;
    // Half as opaque as a Halo light's centre (its light's alpha x brightness): the wax is a
    // background the curves read over.
    let opacity = alpha * brightness * WAX;
    color = mix(color, tint, glow * glow * 0.35 * opacity);
    color = mix(color, tint, body * opacity);
    // The treble puts a sheen on the wax's rim, as light on a glossy surface.
    let sheen = 0.12 + 0.6 * clamp(halo.voices.y, 0.0, 1.0);
    return color + tint * rim * sheen * opacity;
}

// The Rosensweig pool over `color` at `p`.
fn pool(p: vec2<f32>, size: vec2<f32>, color: vec3<f32>) -> vec3<f32> {
    let field = clamp(halo.voices.z, 0.0, 1.0);
    let spacing = POOL_SPACING * size.y;
    // Where the pool lies: parting around the dome, tapering out at the window's edges.
    let dome = min(POOL_DOME * size.y, size.x * 0.5);
    let beside = abs(p.x - size.x * 0.5) - dome;
    let banks = smoothstep(0.0, POOL_DOME_PARTING * size.y, beside)
        * smoothstep(0.0, POOL_EDGE * size.x, p.x)
        * smoothstep(0.0, POOL_EDGE * size.x, size.x - p.x);
    // The front row stands on the pool's front edge; its surface, seen at a low angle, runs
    // back to the back row's feet.
    let front = size.y - POOL_DEPTH * size.y * banks;
    let top = front - POOL_BACK_LIFT * spacing * banks;
    // Stronger on the side the treble is panned to; sharper and taller with the field.
    let side = clamp(p.x / size.x * 2.0 - 1.0, -1.0, 1.0);
    let local = clamp(field * (1.0 + POOL_STEREO * halo.voices.w * side), 0.0, 1.0);
    let k = 1.0 + POOL_SHARPENING * local;
    let peak = POOL_HEIGHT * spacing * local * banks;
    let ink = halo.ground.rgb * POOL_INK;
    var out = color;
    // The pool's body.
    let body = clamp(p.y - top + 0.5, 0.0, 1.0) * step(0.001, banks);
    out = mix(out, ink, body * POOL_ALPHA);
    // The back row, behind: half a spacing over, shorter and darker.
    let back_height = peak * POOL_BACK_SCALE * pow((1.0 + cos(TAU * (p.x / spacing - 0.5))) * 0.5, k);
    let back = clamp(p.y - (top - back_height) + 0.5, 0.0, 1.0) * step(0.5, back_height);
    out = mix(out, halo.ground.rgb * POOL_BACK_INK, back * (1.0 - body) * POOL_ALPHA);
    // The front row, crests at whole spacings.
    let phase = p.x / spacing;
    let height = peak * pow((1.0 + cos(TAU * phase)) * 0.5, k);
    let spike = clamp(p.y - (front - height) + 0.5, 0.0, 1.0) * step(0.5, height);
    out = mix(out, ink, spike * POOL_ALPHA);
    // The sheen: the lit (left) flank only, stronger up the spike.
    let from_crest = fract(phase + 0.5) - 0.5;
    let flank = smoothstep(0.005, 0.06, -from_crest);
    let up = clamp((front - p.y) / max(height, 1.0), 0.0, 1.0);
    return mix(out, LAVENDER, spike * flank * POOL_SHEEN * local * sqrt(up));
}
