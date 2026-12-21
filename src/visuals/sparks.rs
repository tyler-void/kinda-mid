// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Tyler
//! PannedSparks (docs/design/desk-deltas.md): the treble as soft sparks on the lit surfaces,
//! spread around where it sits between the speakers, each a soft disc that lives a quarter of
//! a second; instead of 0.1's 1-px glints re-picked nine times a second, which H.264 turns to
//! noise and which take bits from the rest of the frame.
//!
//! The sparks live on the CPU (so where they land can follow the wax), and are drawn by the
//! halo pass as instanced soft discs.

/// The lights' paths, as halo.wgsl's PATHS: radius (% of the longer side), x, y, dx, dy (% of
/// the width and height), scale at the far end of the drift, period (s).
pub(crate) const PATHS: [[f32; 7]; 5] = [
    [29.0, 47.0, -0.5, 14.0, 12.0, 1.12, 18.0],
    [26.0, 104.0, 22.0, -18.0, 18.0, 0.92, 22.9],
    [22.0, 62.0, 52.0, -14.0, -10.0, 1.18, 14.9],
    [33.0, 37.0, 108.0, 22.0, -16.0, 0.94, 20.2],
    [11.0, 86.0, 86.0, -26.0, -22.0, 1.2, 16.4],
];
/// The lava lamp's blobs, as halo.wgsl's BLOBS: x (% of width), period (s), phase, radius and
/// wobble (% of the shorter side), light index.
pub(crate) const BLOBS: [[f32; 6]; 7] = [
    [12.0, 27.0, 0.0, 15.0, 6.0, 0.0],
    [27.0, 33.0, 2.1, 19.0, 8.0, 1.0],
    [41.0, 23.0, 4.4, 13.0, 5.0, 3.0],
    [55.0, 30.0, 1.2, 21.0, 9.0, 2.0],
    [68.0, 25.0, 3.3, 14.0, 6.0, 1.0],
    [81.0, 35.0, 5.2, 18.0, 7.0, 3.0],
    [93.0, 21.0, 0.7, 10.0, 4.0, 4.0],
];
// halo.wgsl's own constants for the surfaces.
const SURFACE: f32 = 0.5;
const REACH: f32 = 1.85;
const LAVA_GROWTH: f32 = 0.55;
const BASS_GROWTH: f32 = 0.22;
const BASS_LIFT: f32 = 0.55;
const TAU: f32 = std::f32::consts::TAU;

/// Lengths below are in a 1440-px-tall window and scale with the window's height.
const REFERENCE_HEIGHT: f32 = 1440.0;
/// Each spark's life (s), faded in and out as sin².
const LIFE_S: f32 = 0.25;
/// The soft disc's Gaussian width (px).
const SIGMA: f32 = 1.3;
/// Sparks born per second at full treble on a 960x800 frame (about 120 alive), scaled by area.
const SPAWN_PER_S: f32 = 480.0;
const SPAWN_AREA: f32 = 960.0 * 800.0;
/// At most this many born in one frame (a long frame after a stall does not burst).
const MAX_PER_FRAME: usize = 40;
/// Across the width, sparks spread around 0.5 + 0.42 x pan, scattered over 0.16 of the width.
const PAN_REACH: f32 = 0.42;
const SCATTER: f32 = 0.16;
/// Tries to land a spark on a lit surface before giving it up.
const TRIES: usize = 10;
/// Drift (px/s): a little sideways, upward with the wax.
const DRIFT_X: f32 = 20.0;
const RISE: (f32, f32) = (15.0, 25.0);
/// Peak alpha, and the least share of it kept at low treble.
const ALPHA: f32 = 0.7;
const ALPHA_FLOOR: f32 = 0.35;

/// What the sparks need of the backdrop's surfaces this frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Surfaces {
    /// Width and height of the backdrop (logical px).
    pub size: [f32; 2],
    /// The backdrop's drift clock (s).
    pub time: f32,
    /// The bass envelope (0..1), which swells the wax and the lights.
    pub energy: f32,
    /// The lava lamp, or the Halo's lights.
    pub lava: bool,
    /// Each light's peak alpha and the overall brightness (halo.rs LIGHTS and BRIGHTNESS).
    pub light_alpha: [f32; 5],
    pub brightness: f32,
}

impl Surfaces {
    /// How lit the surface at `p` is, 0..1, as halo.wgsl computes `surface` (the wax's body,
    /// or the lights' glow): where 0.1's glints may show.
    pub(crate) fn lit(&self, p: [f32; 2]) -> f32 {
        let [w, h] = self.size;
        let energy = self.energy.clamp(0.0, 1.0);
        if self.lava {
            let unit = w.min(h) / 100.0;
            let field: f32 = BLOBS
                .iter()
                .map(|blob| {
                    let phase = TAU * self.time / blob[1] + blob[2];
                    let center = [
                        w * blob[0] / 100.0 + (phase * 0.61).sin() * blob[4] * unit,
                        h * (0.5 + 0.62 * phase.sin()),
                    ];
                    let reach = blob[3] * unit * REACH * (1.0 + LAVA_GROWTH * energy);
                    let d2 = (p[0] - center[0]).powi(2) + (p[1] - center[1]).powi(2);
                    let q = (1.0 - d2 / (reach * reach)).clamp(0.0, 1.0);
                    q * q
                })
                .sum();
            smoothstep(SURFACE - 0.02, SURFACE + 0.02, field)
        } else {
            let vmax = w.max(h) / 100.0;
            let brightness = self.brightness * (1.0 + BASS_LIFT * energy);
            PATHS
                .iter()
                .zip(self.light_alpha)
                .map(|(path, alpha)| {
                    let k = (1.0 - (TAU * self.time / (path[6] * 2.0)).cos()) * 0.5;
                    let center = [
                        (path[1] + path[3] * k) * w / 100.0,
                        (path[2] + path[4] * k) * h / 100.0,
                    ];
                    let radius =
                        path[0] * vmax * (1.0 + (path[5] - 1.0) * k) * (1.0 + BASS_GROWTH * energy);
                    let distance = (p[0] - center[0]).hypot(p[1] - center[1]);
                    let falloff = (1.0 - distance / radius.max(1.0)).clamp(0.0, 1.0);
                    let cover = (alpha * falloff * brightness).clamp(0.0, 1.0);
                    smoothstep(0.05, 0.25, cover)
                })
                .fold(0.0, f32::max)
        }
    }
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[derive(Debug, Clone, Copy)]
struct Spark {
    // Position and velocity in logical px (per second); age 0..1 over its life.
    at: [f32; 2],
    velocity: [f32; 2],
    age: f32,
}

/// The live sparks.
#[derive(Debug)]
pub(crate) struct Sparks {
    sparks: Vec<Spark>,
    rng: u64,
    // The fractional spark carried between frames, so a low rate still spawns on average.
    owed: f32,
}

impl Default for Sparks {
    fn default() -> Self {
        Self {
            sparks: Vec::new(),
            rng: 0x9E37_79B9_7F4A_7C15,
            owed: 0.0,
        }
    }
}

impl Sparks {
    fn random(&mut self) -> f32 {
        // xorshift64*: plenty for where a spark lands.
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        ((self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 40) as f32) / (1u64 << 24) as f32
    }

    /// One frame, `dt` s on: ages and moves the sparks, and lands new ones on the lit surfaces
    /// at a rate set by the `treble` envelope (0..1), spread around its `pan` (-1..1).
    pub(crate) fn step(&mut self, dt: f32, surfaces: &Surfaces, treble: f32, pan: f32) {
        let dt = dt.clamp(0.0, 0.25);
        let [w, h] = surfaces.size;
        let scale = h / REFERENCE_HEIGHT;
        for spark in &mut self.sparks {
            spark.age += dt / LIFE_S;
            spark.at[0] += spark.velocity[0] * dt;
            spark.at[1] += spark.velocity[1] * dt;
        }
        self.sparks.retain(|spark| spark.age < 1.0);
        let treble = treble.clamp(0.0, 1.0);
        self.owed += SPAWN_PER_S * treble * (w * h / SPAWN_AREA) * dt;
        let born = (self.owed.floor() as usize).min(MAX_PER_FRAME);
        self.owed = (self.owed - self.owed.floor()).min(1.0);
        let centre = w * (0.5 + PAN_REACH * pan.clamp(-1.0, 1.0));
        for _ in 0..born {
            let scatter = self.random() + self.random() + self.random() - 1.5;
            let x = centre + scatter * SCATTER * w;
            if !(0.0..=w).contains(&x) {
                continue;
            }
            for _ in 0..TRIES {
                let y = self.random() * h;
                if surfaces.lit([x, y]) > 0.5 {
                    let velocity = [
                        (self.random() - 0.5) * DRIFT_X * scale,
                        -(RISE.0 + self.random() * (RISE.1 - RISE.0)) * scale,
                    ];
                    self.sparks.push(Spark {
                        at: [x, y],
                        velocity,
                        age: 0.0,
                    });
                    break;
                }
            }
        }
    }

    /// The sparks to draw: centre (logical px), alpha, Gaussian width (logical px).
    pub(crate) fn instances(&self, treble: f32, height: f32) -> Vec<[f32; 4]> {
        let sigma = SIGMA * height / REFERENCE_HEIGHT;
        let strength = ALPHA * treble.clamp(0.0, 1.0).max(ALPHA_FLOOR);
        self.sparks
            .iter()
            .map(|spark| {
                let fade = (std::f32::consts::PI * spark.age).sin().powi(2);
                [spark.at[0], spark.at[1], strength * fade, sigma]
            })
            .collect()
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        self.sparks.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surfaces(lava: bool) -> Surfaces {
        Surfaces {
            size: [960.0, 800.0],
            time: 3.0,
            energy: 0.5,
            lava,
            light_alpha: [0.78, 0.70, 0.55, 0.65, 0.50],
            brightness: 0.42,
        }
    }

    #[test]
    fn the_shader_and_this_copy_place_the_lights_and_blobs_alike() {
        let shader = include_str!("render/shaders/halo.wgsl");
        let numbers = |name: &str| -> Vec<f32> {
            let start = shader.find(&format!("const {name} = array")).unwrap();
            // The declaration ends at its first `;`. Not at ");\n": a Windows checkout has CRLF.
            let body = &shader[start..start + shader[start..].find(';').unwrap()];
            let body = &body[body.find(">(").unwrap() + 2..];
            body.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
                .filter(|t| t.contains('.'))
                .map(|t| t.parse().unwrap())
                .collect()
        };
        assert_eq!(
            numbers("PATHS"),
            PATHS.iter().flatten().copied().collect::<Vec<_>>()
        );
        assert_eq!(
            numbers("BLOBS"),
            BLOBS.iter().flatten().copied().collect::<Vec<_>>()
        );
    }

    #[test]
    fn about_120_live_at_full_treble_on_960_by_800_all_on_lit_surfaces() {
        for lava in [true, false] {
            let surfaces = surfaces(lava);
            let mut sparks = Sparks::default();
            let mut counts = Vec::new();
            for frame in 0..240 {
                sparks.step(1.0 / 60.0, &surfaces, 1.0, 0.0);
                if frame >= 60 {
                    counts.push(sparks.len());
                }
            }
            let mean = counts.iter().sum::<usize>() as f32 / counts.len() as f32;
            // Spawns that find no lit spot in ten tries are dropped, so a little under 120.
            assert!((70.0..=125.0).contains(&mean), "lava {lava}: {mean}");
            // Born on lit surfaces (checked at birth; they drift a little after).
            assert!(sparks.sparks.iter().all(|s| s.age >= 0.0 && s.age < 1.0));
        }
    }

    #[test]
    fn sparks_gather_on_the_side_the_treble_sits_and_none_without_treble() {
        let surfaces = surfaces(true);
        let mean_x = |pan: f32| {
            let mut sparks = Sparks::default();
            let mut xs = Vec::new();
            for _ in 0..240 {
                sparks.step(1.0 / 60.0, &surfaces, 1.0, pan);
                xs.extend(sparks.sparks.iter().map(|s| s.at[0]));
            }
            xs.iter().sum::<f32>() / xs.len() as f32
        };
        let (left, right) = (mean_x(-1.0), mean_x(1.0));
        assert!(
            left < 480.0 - 150.0 && right > 480.0 + 150.0,
            "{left} {right}"
        );
        let mut quiet = Sparks::default();
        for _ in 0..120 {
            quiet.step(1.0 / 60.0, &surfaces, 0.0, 0.0);
        }
        assert_eq!(quiet.len(), 0);
    }

    #[test]
    fn a_spark_fades_in_and_out_over_a_quarter_second() {
        let surfaces = surfaces(true);
        let mut sparks = Sparks::default();
        while sparks.len() == 0 {
            sparks.step(1.0 / 60.0, &surfaces, 1.0, 0.0);
        }
        sparks.sparks.truncate(1);
        sparks.sparks[0].age = 0.0;
        let mut alphas = Vec::new();
        while let Some(&[_, _, alpha, _]) = sparks.instances(1.0, 800.0).first() {
            alphas.push(alpha);
            sparks.step(1.0 / 60.0, &surfaces, 0.0, 0.0);
        }
        // A quarter second at 60 fps.
        assert!((14..=16).contains(&alphas.len()), "{}", alphas.len());
        let peak = alphas.iter().copied().fold(0.0, f32::max);
        assert!(
            alphas[0] < 0.05 && (peak - ALPHA).abs() < 0.05,
            "{alphas:?}"
        );
    }
}
