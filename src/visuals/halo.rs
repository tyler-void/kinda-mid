// SPDX-License-Identifier: GPL-3.0-or-later
//! The Halo backdrop behind the main window's visuals, drawn as one full-window quad, and the
//! film grain over them (`grain`), drawn last so it lies over every layer. Each part of the music moves its own layer, always the same way: the layer
//! drifts on its own clock and the music only changes how big, bright or bent it is.
//! - bass: the lights (or the lava lamp's wax) swell;
//! - mids: a mouth drawn in ridgelines that speaks: the voice's first formant opens the jaw, the
//!   second against the first spreads or rounds the lips, and the fine mid detail ripples it;
//! - treble: the surfaces catch light, as glints on the wax (or the lights) and a sheen on its rim;
//!   or, with soft sparks (PannedSparks), as soft discs where the treble sits left or right.
//!
//! With chord colours on, the harmony tints the room: the lights (and the wax) take the colours
//! of the chord being played, set round the circle of fifths.

use crate::beats::{BeatsHandle, Position};
use crate::dsp::PITCH_CLASSES;
use crate::util::color::{color_to_rgba, lerp_color};
use crate::visuals::envelopes::{RELEASE_S, follow};
use crate::visuals::registry::VisualContent;
use crate::visuals::render::common::{RenderPipelineSpec, create_render_pipeline};
use crate::visuals::sparks::{Sparks, Surfaces};
use iced::advanced::widget::Widget;
use iced::{Color, Element, Rectangle};
use std::cell::RefCell;
use std::time::Instant;

/// Where the mouth sits: top and bottom row (share of the height), width and centre (share of
/// the width). 0.1 spans the window; the open floor narrows it and puts its lips just under the
/// line, centred over the stereometer's dome (docs/design/desk-deltas.md, Layout).
const MOUTH_STACKED: [f32; 4] = [0.16, 0.94, 0.66, 0.5];
const MOUTH_OPEN: [f32; 4] = [0.24, 0.74, 0.40, 0.5];

/// Catppuccin Mocha's crust: the ground under the lights.
pub const GROUND: Color = Color::from_rgb8(0x11, 0x11, 0x1B);
/// Peach, pink, their bridge, mauve and a small teal spark, with each light's peak alpha.
const LIGHTS: [(Color, f32); 5] = [
    (Color::from_rgb8(250, 179, 135), 0.78),
    (Color::from_rgb8(245, 194, 231), 0.70),
    (Color::from_rgb8(248, 187, 183), 0.55),
    (Color::from_rgb8(203, 166, 247), 0.65),
    (Color::from_rgb8(148, 226, 213), 0.50),
];
/// The 12 Catppuccin Mocha accents round the circle of fifths, from C: C red, G peach, D yellow,
/// A green, E teal, B sky, F# sapphire, C# blue, G# lavender, D# mauve, A# pink, F maroon.
/// Rosewater and flamingo stay out: they are kept for glints and sparks.
const CIRCLE: [Color; PITCH_CLASSES] = [
    Color::from_rgb8(0xF3, 0x8B, 0xA8),
    Color::from_rgb8(0xFA, 0xB3, 0x87),
    Color::from_rgb8(0xF9, 0xE2, 0xAF),
    Color::from_rgb8(0xA6, 0xE3, 0xA1),
    Color::from_rgb8(0x94, 0xE2, 0xD5),
    Color::from_rgb8(0x89, 0xDC, 0xEB),
    Color::from_rgb8(0x74, 0xC7, 0xEC),
    Color::from_rgb8(0x89, 0xB4, 0xFA),
    Color::from_rgb8(0xB4, 0xBE, 0xFE),
    Color::from_rgb8(0xCB, 0xA6, 0xF7),
    Color::from_rgb8(0xF5, 0xC2, 0xE7),
    Color::from_rgb8(0xEB, 0xA0, 0xAC),
];
/// The chord estimate hears the chroma averaged over this long (s), so passing notes blur away.
const CHROMA_SMOOTHING_S: f32 = 0.6;
/// A new root takes over only when its triad scores this much above the current root's.
const ROOT_MARGIN: f32 = 1.12;
/// A light's colour is 95% of the way to a new chord's colour after this long (s).
const COLOUR_EASE_S: f32 = 2.5;
/// Dimmer than a web page's Halo: here the lights sit behind curves that must stay readable.
const BRIGHTNESS: f32 = 0.42;
const GRAIN: f32 = 0.05;
/// The strings' and motes' colours, cold to hot: ink-muted, lavender, mauve, spark teal.
const CONTOURS: [Color; 4] = [
    Color::from_rgb8(108, 112, 134),
    Color::from_rgb8(180, 190, 254),
    Color::from_rgb8(203, 166, 247),
    Color::from_rgb8(148, 226, 213),
];

use crate::visuals::spectrum::state::MID_DETAIL;

/// The mid detail rides on springs in groups of `POINTS`, each group at its own pitch, so the
/// ripple on the mouth never moves in lockstep.
const GROUPS: usize = 8;
const POINTS: usize = MID_DETAIL / GROUPS;
const STRING_HZ: [f32; GROUPS] = [3.1, 4.3, 3.6, 4.9, 3.4, 4.6, 3.9, 4.1];
// Below 1, so a point overshoots and settles back within about half a second.
const STRING_DAMPING: f32 = 0.3;
// A point whose level rises is also plucked, so onsets leap.
const PLUCK: f32 = 9.0;
// The mouth: formant bands within the mid detail (Hz), and how its jaw and lips move.
const FIRST_FORMANT: (f32, f32) = (300.0, 1_000.0);
const SECOND_FORMANT: (f32, f32) = (1_000.0, 3_000.0);
const MOUTH_HZ: f32 = 5.5;
const MOUTH_DAMPING: f32 = 0.45;

/// One string as a damped spring: bend (fraction of its reach) and how fast it is moving.
#[derive(Clone, Copy, Default)]
struct Spring {
    bend: f32,
    speed: f32,
    // Jaw and lips move heavier than the ripple.
    mouth: bool,
}

impl Spring {
    fn damping(&self) -> f32 {
        if self.mouth {
            MOUTH_DAMPING
        } else {
            STRING_DAMPING
        }
    }

    // Semi-implicit Euler in small steps: stable at any frame rate.
    fn step(&mut self, target: f32, hz: f32, dt: f32) {
        const STEP: f32 = 1.0 / 240.0;
        let omega = std::f32::consts::TAU * hz;
        let mut left = dt;
        while left > 0.0 {
            let h = left.min(STEP);
            let pull =
                omega * omega * (target - self.bend) - 2.0 * self.damping() * omega * self.speed;
            self.speed += pull * h;
            self.bend += self.speed * h;
            left -= h;
        }
    }
}

/// Where pitch class `class` (C = 0, C# = 1, ...) sits round the circle of fifths (C = 0, G = 1, ...).
fn circle_position(class: usize) -> usize {
    class * 7 % PITCH_CLASSES
}

/// How well the chroma fits a triad on `root`: root + third + fifth, plus half the root again
/// (so a chord is told from its relative), the larger of major and minor; and whether the minor won.
fn triad_score(chroma: &[f32; PITCH_CLASSES], root: usize) -> (f32, bool) {
    let at = |interval: usize| chroma[(root + interval) % PITCH_CLASSES];
    let (major, minor) = (at(4), at(3));
    (1.5 * at(0) + at(7) + major.max(minor), minor > major)
}

/// The root the chord estimate holds after hearing `chroma`: the best triad's, unless `current`
/// scores within `ROOT_MARGIN` of it. Silence keeps the current root.
fn choose_root(chroma: &[f32; PITCH_CLASSES], current: Option<usize>) -> Option<usize> {
    let scores: [f32; PITCH_CLASSES] = std::array::from_fn(|root| triad_score(chroma, root).0);
    let (best, &top) = scores
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))?;
    if top.is_nan() || top <= f32::MIN_POSITIVE {
        return current;
    }
    match current {
        Some(root) if top <= scores[root] * ROOT_MARGIN => Some(root),
        _ => Some(best),
    }
}

/// The five lights' colours for a chord on `root`, in 0.1's slots: the root, the next fifth,
/// their mix (the slot of 0.1's bridge light), the previous fifth and the fifth after next.
/// Neighbours on the circle are the closely related chords, so the lit colours are analogous.
fn chord_lights(root: usize) -> [Color; 5] {
    let position = circle_position(root);
    let at = |step: usize| CIRCLE[(position + step) % PITCH_CLASSES];
    [
        at(0),
        at(1),
        lerp_color(at(0), at(1), 0.5),
        at(PITCH_CLASSES - 1),
        at(2),
    ]
}

/// The chord estimate and the lights' colours easing toward it.
#[derive(Clone, Copy)]
struct ChordColours {
    // The chroma smoothed over `CHROMA_SMOOTHING_S`.
    chroma: [f32; PITCH_CLASSES],
    root: Option<usize>,
    colours: [Color; 5],
}

impl Default for ChordColours {
    // Until a chord is heard, 0.1's colours.
    fn default() -> Self {
        Self {
            chroma: [0.0; PITCH_CLASSES],
            root: None,
            colours: LIGHTS.map(|(color, _)| color),
        }
    }
}

impl ChordColours {
    fn advance(&mut self, chroma: &[f32; PITCH_CLASSES], dt: f32) -> [Color; 5] {
        let smoothing = 1.0 - (-dt / CHROMA_SMOOTHING_S).exp();
        for (smoothed, &energy) in self.chroma.iter_mut().zip(chroma) {
            *smoothed += (energy.max(0.0) - *smoothed) * smoothing;
        }
        self.root = choose_root(&self.chroma, self.root);
        if let Some(root) = self.root {
            // e^-3 is 5% left: there at `COLOUR_EASE_S`.
            let ease = 1.0 - (-3.0 * dt / COLOUR_EASE_S).exp();
            for (colour, target) in self.colours.iter_mut().zip(chord_lights(root)) {
                *colour = lerp_color(*colour, target, ease);
            }
        }
        self.colours
    }
}

pub struct HaloState {
    // The wall clock of the last frame drawn, for `tick`.
    last: Option<Instant>,
    // Seconds the backdrop has drifted: every frame's full dt, stalls included, so the drift keeps
    // wall time across a hidden window or a suspend.
    time: f32,
    // Bass, mid and treble envelopes, 0..1.
    energy: [f32; 3],
    strings: [Spring; MID_DETAIL],
    targets: [f32; MID_DETAIL],
    // How open the jaw is (0..1) and how spread the lips are (-1 round .. 1 wide).
    mouth: [Spring; 2],
    // The treble's soft sparks, when they replace the glints.
    sparks: Sparks,
    chord: ChordColours,
    on_beat: OnBeat,
}

impl Default for HaloState {
    fn default() -> Self {
        Self {
            last: None,
            time: 0.0,
            energy: [0.0; 3],
            strings: [Spring::default(); MID_DETAIL],
            targets: [0.0; MID_DETAIL],
            mouth: [Spring {
                mouth: true,
                ..Spring::default()
            }; 2],
            sparks: Sparks::default(),
            chord: ChordColours::default(),
            on_beat: OnBeat::default(),
        }
    }
}

/// Beats swell to the bass's own recent loudness, which this remembers for about this long (s).
const LOUDNESS_RELEASE_S: f32 = 3.0;
/// How long the lights take to go from following the bass to landing on the beats, and back (s).
const ON_BEAT_S: f32 = 0.5;

/// The bass swell on the beats (Cargo feature `beats`): while there is a steady beat the lights
/// swell on each predicted beat, biggest on the first of the bar and as big as the bass has
/// lately been, instead of with the bass level itself.
#[derive(Default)]
struct OnBeat {
    // The bass envelope's recent peak.
    loudness: f32,
    swell: f32,
    // 0 following the bass, 1 on the beats.
    mix: f32,
}

impl OnBeat {
    fn advance(&mut self, dt: f32, bass: f32, beat: Option<Position>) -> f32 {
        self.loudness = bass.max(follow(self.loudness, 0.0, dt, LOUDNESS_RELEASE_S));
        let step = dt / ON_BEAT_S;
        match beat {
            Some(beat) => {
                self.swell = self.loudness * beat.swell();
                self.mix = (self.mix + step).min(1.0);
            }
            None => {
                self.swell = follow(self.swell, 0.0, dt, RELEASE_S[0]);
                self.mix = (self.mix - step).max(0.0);
            }
        }
        bass + (self.swell - bass) * self.mix
    }
}

/// What one frame of the backdrop needs from the music.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Frame {
    pub(crate) time: f32,
    pub(crate) energy: [f32; 3],
    pub(crate) strings: [f32; MID_DETAIL],
    pub(crate) mouth: [f32; 2],
    /// The mids' first and second formant levels (0..1) the mouth follows.
    pub(crate) formants: [f32; 2],
    /// The lights' colours; their peak alphas stay `LIGHTS`'.
    pub(crate) lights: [Color; 5],
}

/// The mean of the mid detail over `band` (Hz); the detail spans 250 Hz-4 kHz, log-spaced.
fn formant(detail: &[f32; MID_DETAIL], band: (f32, f32)) -> f32 {
    let index = |f: f32| {
        ((f / 250.0).ln() / 16f32.ln() * MID_DETAIL as f32).clamp(0.0, MID_DETAIL as f32) as usize
    };
    let (start, end) = (index(band.0), index(band.1));
    let points = &detail[start..end.max(start + 1).min(MID_DETAIL)];
    points.iter().sum::<f32>() / points.len().max(1) as f32
}

impl HaloState {
    /// Wall-clock seconds since the last frame drawn; 0 for the first.
    fn tick(&mut self, now: Instant) -> f32 {
        let dt = self
            .last
            .map_or(0.0, |last| now.duration_since(last).as_secs_f32());
        self.last = Some(now);
        dt
    }

    /// One frame, `dt` seconds after the last: the drift clock takes all of it; the envelopes and
    /// springs at most 0.25 s, so the first frame after a stall is one long step, not a jump.
    /// Moves each band's envelope toward its level (0..1) and the strings after the mids. Takes
    /// time as a number, so it runs as well on a synthetic clock (offline analysis, tests).
    /// With chord colours on (`chroma` is `Some`), the lights' colours follow the harmony.
    pub(crate) fn advance(
        &mut self,
        dt: f32,
        voices: [f32; 3],
        detail: [f32; MID_DETAIL],
        chroma: Option<&[f32; PITCH_CLASSES]>,
    ) -> Frame {
        self.time += dt.max(0.0);
        let dt = dt.clamp(0.0, 0.25);
        for ((energy, voice), release) in self.energy.iter_mut().zip(voices).zip(RELEASE_S) {
            *energy = follow(*energy, voice.clamp(0.0, 1.0), dt, release);
        }
        for (k, (point, target)) in self.strings.iter_mut().zip(&mut self.targets).enumerate() {
            let level = detail[k].clamp(0.0, 1.0);
            point.speed += (level - *target).max(0.0) * PLUCK;
            *target = level;
            point.step(level, STRING_HZ[k / POINTS], dt);
            point.bend = point.bend.clamp(-1.0, 1.6);
        }
        // Open vowels carry their energy low (first formant), spread ones high (second).
        let (first, second) = (
            formant(&detail, FIRST_FORMANT),
            formant(&detail, SECOND_FORMANT),
        );
        let open = (first * 1.3).min(1.0);
        let shape = (second - first) / (first + second + 0.1) * 1.6;
        let spread = shape.clamp(-1.0, 1.0) * open.max(0.2);
        for (spring, target) in self.mouth.iter_mut().zip([open, spread]) {
            spring.step(target, MOUTH_HZ, dt);
        }
        let lights = match chroma {
            Some(chroma) => self.chord.advance(chroma, dt),
            // Off: 0.1's colours, and the next time it is turned on it starts from them.
            None => {
                self.chord = ChordColours::default();
                LIGHTS.map(|(color, _)| color)
            }
        };
        Frame {
            time: self.time,
            energy: self.energy,
            strings: self.strings.map(|string| string.bend),
            mouth: self.mouth.map(|spring| spring.bend),
            formants: [first, second],
            lights,
        }
    }
}

struct Halo<'a> {
    state: &'a RefCell<HaloState>,
    spectrum: Option<&'a VisualContent>,
    lava: bool,
    open_floor: bool,
    soft_sparks: bool,
    chroma: bool,
    beats: &'a BeatsHandle,
}

/// The backdrop, sized to fill; `spectrum` drives the bass pulse when it is shown, and `lava`
/// draws the lights as merging metaballs instead of soft glows. `open_floor` places the mouth
/// for the open-floor layout; `soft_sparks` draws the treble as soft sparks placed by its pan
/// instead of 0.1's glints; `chroma` colours the lights by the chord being played; while `beats`
/// hears a steady beat, the lights swell on it.
pub(crate) fn halo<'a, M: 'a>(
    state: &'a RefCell<HaloState>,
    spectrum: Option<&'a VisualContent>,
    lava: bool,
    open_floor: bool,
    soft_sparks: bool,
    chroma: bool,
    beats: &'a BeatsHandle,
) -> Element<'a, M> {
    Element::new(Halo {
        state,
        spectrum,
        lava,
        open_floor,
        soft_sparks,
        chroma,
        beats,
    })
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for Halo<'_> {
    crate::macros::widget_method!(layout
        iced::Size::new(iced::Length::Fill, iced::Length::Fill)
    );

    crate::macros::widget_method!(draw this; _, renderer, _, _, layout, _, _ => {
        use iced_wgpu::primitive::Renderer as _;
        let (voices, detail, treble_pan, chroma) = match this.spectrum {
            Some(VisualContent::Spectrum(state)) => {
                let state = state.borrow();
                (state.voices(), state.mid_detail(), state.treble_pan(), state.chroma())
            }
            _ => ([0.0; 3], [0.0; MID_DETAIL], 0.0, [0.0; PITCH_CLASSES]),
        };
        let chroma = this.chroma.then_some(&chroma);
        let bounds = layout.bounds();
        let lava = this.lava;
        let mut state = this.state.borrow_mut();
        let now = Instant::now();
        let dt = state.tick(now);
        let mut frame = state.advance(dt, voices, detail, chroma);
        let beat = this.beats.borrow_mut().position(now);
        frame.energy[0] = state.on_beat.advance(dt.min(0.25), frame.energy[0], beat);
        let sparks = if this.soft_sparks {
            let surfaces = Surfaces {
                size: [bounds.width, bounds.height],
                time: frame.time,
                energy: frame.energy[0],
                lava,
                light_alpha: LIGHTS.map(|(_, alpha)| alpha),
                brightness: BRIGHTNESS,
            };
            state.sparks.step(dt, &surfaces, frame.energy[2], treble_pan);
            state.sparks.instances(frame.energy[2], bounds.height)
        } else {
            state.sparks = Sparks::default();
            Vec::new()
        };
        let mouth = if this.open_floor { MOUTH_OPEN } else { MOUTH_STACKED };
        let soft_sparks = this.soft_sparks;
        renderer.draw_primitive(
            bounds,
            HaloParams { bounds, frame, lava, mouth, soft_sparks, sparks },
        );
    });
}

#[derive(Debug, Clone)]
pub struct HaloParams {
    bounds: Rectangle,
    frame: Frame,
    lava: bool,
    mouth: [f32; 4],
    // PannedSparks: the glints off, and the sparks to draw (centre, alpha, width; logical px).
    soft_sparks: bool,
    sparks: Vec<[f32; 4]>,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    ground: [f32; 4],
    lights: [[f32; 4]; 5],
    motion: [f32; 4],
    size: [f32; 4],
    voices: [f32; 4],
    contours: [[f32; 4]; 4],
    strings: [[f32; 4]; MID_DETAIL / 4],
    mouth: [f32; 4],
    mouth_geometry: [f32; 4],
}

impl HaloParams {
    fn uniforms(&self, scale: f32) -> Uniforms {
        Uniforms {
            ground: color_to_rgba(GROUND),
            lights: std::array::from_fn(|i| {
                let [r, g, b, _] = color_to_rgba(self.frame.lights[i]);
                [r, g, b, LIGHTS[i].1]
            }),
            motion: [
                self.frame.time,
                self.frame.energy[0],
                BRIGHTNESS,
                if self.soft_sparks { 1.0 } else { 0.0 },
            ],
            size: [
                self.bounds.width * scale,
                self.bounds.height * scale,
                if self.lava { 1.0 } else { 0.0 },
                0.0,
            ],
            voices: [self.frame.energy[1], self.frame.energy[2], 0.0, 0.0],
            contours: CONTOURS.map(color_to_rgba),
            strings: std::array::from_fn(|i| {
                std::array::from_fn(|j| self.frame.strings[i * 4 + j])
            }),
            mouth: [self.frame.mouth[0], self.frame.mouth[1], 0.0, 0.0],
            mouth_geometry: self.mouth,
        }
    }
}

pub struct HaloPipeline {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    sparks: SparkPipeline,
}

/// The soft sparks' pass: instanced Gaussian discs added over the backdrop.
struct SparkPipeline {
    pipeline: wgpu::RenderPipeline,
    view: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    instances: wgpu::Buffer,
    capacity: usize,
    count: u32,
}

const SPARK_INSTANCE: u64 = size_of::<[f32; 4]>() as u64;

impl SparkPipeline {
    fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        const LABEL: &str = "Halo sparks";
        let shader = device.create_shader_module(wgpu::include_wgsl!("render/shaders/sparks.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(LABEL),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let view = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(LABEL),
            size: size_of::<[f32; 4]>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(LABEL),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: view.as_entire_binding(),
            }],
        });
        // Added to what is under it, as light: the prototype's "lighter" compositing.
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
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
                    array_stride: SPARK_INSTANCE,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4],
                }],
                bind_group_layouts: &[&layout],
                blend: Some(wgpu::BlendState {
                    color: add,
                    alpha: add,
                }),
                write_mask: wgpu::ColorWrites::ALL,
            },
        );
        let capacity = 1024;
        Self {
            pipeline,
            view,
            bind_group,
            instances: Self::instance_buffer(device, capacity),
            capacity,
            count: 0,
        }
    }

    fn instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Halo spark instances"),
            size: capacity as u64 * SPARK_INSTANCE,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        })
    }

    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        sparks: &[[f32; 4]],
        view: [f32; 4],
    ) {
        if sparks.len() > self.capacity {
            self.capacity = sparks.len().next_power_of_two();
            self.instances = Self::instance_buffer(device, self.capacity);
        }
        self.count = sparks.len() as u32;
        if !sparks.is_empty() {
            queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(sparks));
            queue.write_buffer(&self.view, 0, bytemuck::bytes_of(&view));
        }
    }

    fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bind_group, &[]);
        pass.set_vertex_buffer(
            0,
            self.instances
                .slice(..u64::from(self.count) * SPARK_INSTANCE),
        );
        pass.draw(0..4, 0..self.count);
    }
}

impl iced_wgpu::primitive::Pipeline for HaloPipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        const LABEL: &str = "Halo backdrop";
        let shader = device.create_shader_module(wgpu::include_wgsl!("render/shaders/halo.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(LABEL),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(LABEL),
            size: size_of::<Uniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(LABEL),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let pipeline = create_render_pipeline(
            device,
            format,
            RenderPipelineSpec {
                label: LABEL,
                shader: &shader,
                vertex_entry: "vs_main",
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                fragment_entry: "fs_main",
                buffers: &[],
                bind_group_layouts: &[&layout],
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            },
        );
        Self {
            pipeline,
            uniforms,
            bind_group,
            sparks: SparkPipeline::new(device, format),
        }
    }
}

impl iced_wgpu::primitive::Primitive for HaloParams {
    type Pipeline = HaloPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        viewport: &iced::advanced::graphics::Viewport,
    ) {
        let scale = viewport.scale_factor();
        let uniforms = self.uniforms(scale);
        queue.write_buffer(&pipeline.uniforms, 0, bytemuck::bytes_of(&uniforms));
        pipeline.sparks.prepare(
            device,
            queue,
            &self.sparks,
            [
                self.bounds.width * scale,
                self.bounds.height * scale,
                scale,
                0.0,
            ],
        );
    }

    fn draw(&self, pipeline: &Self::Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        pass.set_pipeline(&pipeline.pipeline);
        pass.set_bind_group(0, &pipeline.bind_group, &[]);
        pass.draw(0..4, 0..1);
        pipeline.sparks.draw(pass);
        true
    }
}

/// The film grain over the whole window, drawn after every visual (the last layer of the stack),
/// so the specks lie over the curves and labels as over the backdrop. It only draws: with no
/// mouse interaction it never takes the cursor from the visuals beneath.
pub(crate) fn grain<'a, M: 'a>() -> Element<'a, M> {
    Element::new(Grain)
}

struct Grain;

impl<M> Widget<M, iced::Theme, iced::Renderer> for Grain {
    crate::macros::widget_method!(layout
        iced::Size::new(iced::Length::Fill, iced::Length::Fill)
    );

    crate::macros::widget_method!(draw _this; _, renderer, _, _, layout, _, _ => {
        use iced_wgpu::primitive::Renderer as _;
        renderer.draw_primitive(layout.bounds(), GrainParams);
    });
}

#[derive(Debug, Clone)]
pub struct GrainParams;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct GrainUniforms {
    params: [f32; 4],
}

pub struct GrainPipeline {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl iced_wgpu::primitive::Pipeline for GrainPipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        const LABEL: &str = "Film grain";
        let shader = device.create_shader_module(wgpu::include_wgsl!("render/shaders/grain.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(LABEL),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(LABEL),
            size: size_of::<GrainUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(LABEL),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        let pipeline = create_render_pipeline(
            device,
            format,
            RenderPipelineSpec {
                label: LABEL,
                shader: &shader,
                vertex_entry: "vs_main",
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                fragment_entry: "fs_main",
                buffers: &[],
                bind_group_layouts: &[&layout],
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            },
        );
        Self {
            pipeline,
            uniforms,
            bind_group,
        }
    }
}

impl iced_wgpu::primitive::Primitive for GrainParams {
    type Pipeline = GrainPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        _viewport: &iced::advanced::graphics::Viewport,
    ) {
        let uniforms = GrainUniforms {
            params: [GRAIN, 0.0, 0.0, 0.0],
        };
        queue.write_buffer(&pipeline.uniforms, 0, bytemuck::bytes_of(&uniforms));
    }

    fn draw(&self, pipeline: &Self::Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        pass.set_pipeline(&pipeline.pipeline);
        pass.set_bind_group(0, &pipeline.bind_group, &[]);
        pass.draw(0..4, 0..1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn halo_shader_parses_and_validates() {
        crate::visuals::render::common::shader_module(include_str!("render/shaders/halo.wgsl"));
        crate::visuals::render::common::shader_module(include_str!("render/shaders/grain.wgsl"));
        crate::visuals::render::common::shader_module(include_str!("render/shaders/sparks.wgsl"));
    }

    #[test]
    fn uniforms_match_the_shader_layout() {
        // ground + 5 lights + motion + size + voices + 4 colours + 32 detail blocks + mouth
        // + the mouth's placement.
        assert_eq!(size_of::<Uniforms>(), (15 + MID_DETAIL / 4) * 16);
    }

    #[test]
    fn the_drift_clock_keeps_wall_time_while_envelopes_take_capped_steps() {
        let mut state = HaloState::default();
        state.advance(0.0, [0.0; 3], [0.0; MID_DETAIL], None);
        state.advance(1.0 / 60.0, [0.0; 3], [0.0; MID_DETAIL], None);
        // A 30 s stall (a hidden window): the drift moves on the full 30 s ...
        let frame = state.advance(30.0, [1.0; 3], [0.0; MID_DETAIL], None);
        assert!(
            (frame.time - (30.0 + 1.0 / 60.0)).abs() < 1e-3,
            "{}",
            frame.time
        );
        // ... the envelopes one 0.25 s step: exactly what 0.25 s would have done.
        let mut capped = HaloState::default();
        capped.advance(0.0, [0.0; 3], [0.0; MID_DETAIL], None);
        capped.advance(1.0 / 60.0, [0.0; 3], [0.0; MID_DETAIL], None);
        assert_eq!(
            frame.energy,
            capped
                .advance(0.25, [1.0; 3], [0.0; MID_DETAIL], None)
                .energy
        );
        // tick: wall-clock seconds since the last frame, 0 for the first.
        let mut ticking = HaloState::default();
        let t0 = Instant::now();
        assert_eq!(ticking.tick(t0), 0.0);
        let dt = ticking.tick(t0 + std::time::Duration::from_millis(40));
        assert!((dt - 0.04).abs() < 1e-6, "{dt}");
    }

    #[test]
    fn bass_envelope_rises_fast_and_falls_slowly() {
        let mut state = HaloState::default();
        state.advance(0.0, [0.0; 3], [0.0; MID_DETAIL], None);
        let [up, ..] = state
            .advance(0.05, [1.0, 0.0, 0.0], [0.0; MID_DETAIL], None)
            .energy;
        assert!(up > 0.6, "{up}");
        let [down, ..] = state
            .advance(0.05, [0.0; 3], [0.0; MID_DETAIL], None)
            .energy;
        assert!(down > 0.5 * up, "{down} vs {up}");
        // A stalled frame is capped, so the first frame after a pause cannot jump.
        let [after_pause, ..] = state
            .advance(30.0, [1.0; 3], [0.0; MID_DETAIL], None)
            .energy;
        assert!(after_pause < 1.0);
    }

    #[test]
    fn the_mouth_opens_for_ah_spreads_for_ee_and_closes_in_silence() {
        // Mid detail with energy only around `band` (Hz).
        let vowel = |band: (f32, f32)| {
            std::array::from_fn::<f32, MID_DETAIL, _>(|k| {
                let f = 250.0 * 16f32.powf((k as f32 + 0.5) / MID_DETAIL as f32);
                if (band.0..band.1).contains(&f) {
                    0.9
                } else {
                    0.0
                }
            })
        };
        let settle = |detail: [f32; MID_DETAIL]| {
            let mut state = HaloState::default();
            (0..90)
                .map(|_| state.advance(0.016, [0.0; 3], detail, None).mouth)
                .last()
                .unwrap()
        };
        let [ah_open, ah_spread] = settle(vowel((400.0, 1_000.0)));
        let [ee_open, ee_spread] = settle(vowel((300.0, 3_000.0)));
        let [quiet_open, _] = settle([0.0; MID_DETAIL]);
        assert!(ah_open > 0.8 && ah_spread < 0.0, "ah {ah_open} {ah_spread}");
        assert!(ee_spread > ah_spread, "ee {ee_open} {ee_spread}");
        assert!(quiet_open.abs() < 0.02, "{quiet_open}");
    }

    #[test]
    fn strings_leap_with_their_slice_and_spring_back_straight() {
        let mut state = HaloState::default();
        state.advance(0.0, [0.0; 3], [0.0; MID_DETAIL], None);
        let frame = |state: &mut HaloState, detail: [f32; MID_DETAIL]| {
            state.advance(0.016, [0.0; 3], detail, None).strings
        };
        // Only the lowest string's slice sounds: it leaps (overshooting), the others stay still.
        let mut detail = [0.0; MID_DETAIL];
        detail[..POINTS].fill(1.0);
        let frames: Vec<_> = (0..20).map(|_| frame(&mut state, detail)).collect();
        let peak = frames.iter().map(|s| s[0]).fold(0.0, f32::max);
        assert!(peak > 1.0, "{peak}");
        assert!(frames.iter().all(|s| s[POINTS..].iter().all(|&b| b == 0.0)));
        // It stops: soon every point is back at rest.
        let rest = (0..120)
            .map(|_| frame(&mut state, [0.0; MID_DETAIL]))
            .last()
            .unwrap();
        assert!(
            rest.iter().all(|bend| bend.abs() < 0.02),
            "{:?}",
            &rest[..4]
        );
    }

    // A chroma with energy `level` in each of `classes`.
    fn chroma_of(notes: &[(usize, f32)]) -> [f32; PITCH_CLASSES] {
        let mut chroma = [0.0; PITCH_CLASSES];
        for &(class, level) in notes {
            chroma[class] = level;
        }
        chroma
    }

    #[test]
    fn a_pure_triad_from_the_spectrum_names_its_root_and_quality() {
        // C-E-G and its octave through the dsp's chroma pass, on the spectrum's own bin grid.
        let bins: Vec<f32> = (0..4_096).map(|k| k as f32 * 48_000.0 / 16_384.0).collect();
        let mut db = vec![-120.0; bins.len()];
        for hz in [130.81, 164.81, 196.0, 261.63, 329.63, 392.0] {
            db[(hz * 16_384.0 / 48_000.0_f32).round() as usize] = -24.0;
        }
        let chroma = crate::dsp::chroma(&bins, &db, -120.0);
        assert_eq!(choose_root(&chroma, None), Some(0));
        assert!(!triad_score(&chroma, 0).1, "C major, not minor");
        // A minor (A-C-E) shares two notes with C major and still names A, minor.
        let a_minor = chroma_of(&[(9, 1.0), (0, 1.0), (4, 1.0)]);
        assert_eq!(choose_root(&a_minor, None), Some(9));
        assert!(triad_score(&a_minor, 9).1);
        // Silence names nothing, and keeps whatever was named.
        assert_eq!(choose_root(&[0.0; PITCH_CLASSES], None), None);
        assert_eq!(choose_root(&[0.0; PITCH_CLASSES], Some(4)), Some(4));
    }

    #[test]
    fn a_new_root_wins_only_by_twelve_percent() {
        // C and F# share no triad note, so each scores only its own root (1.5 x its energy) and
        // every other root scores at most one of the two energies.
        let held = |f_sharp: f32| choose_root(&chroma_of(&[(0, 1.0), (6, f_sharp)]), Some(0));
        assert_eq!(held(1.10), Some(0), "10% louder does not take over");
        assert_eq!(held(1.119), Some(0));
        assert_eq!(held(1.13), Some(6), "13% louder does");
        // With nothing held, the best root wins outright.
        assert_eq!(
            choose_root(&chroma_of(&[(0, 1.0), (6, 1.01)]), None),
            Some(6)
        );
    }

    #[test]
    fn the_circle_of_fifths_maps_each_root_to_its_accent_and_neighbours() {
        let hex = |color: Color| {
            let [r, g, b, _] = color.into_rgba8();
            format!("#{r:02x}{g:02x}{b:02x}")
        };
        // C G D A E B F# C# G# D# A# F, as pitch classes.
        let fifths = [0, 7, 2, 9, 4, 11, 6, 1, 8, 3, 10, 5];
        let accents = [
            "#f38ba8", "#fab387", "#f9e2af", "#a6e3a1", "#94e2d5", "#89dceb", "#74c7ec", "#89b4fa",
            "#b4befe", "#cba6f7", "#f5c2e7", "#eba0ac",
        ];
        for (step, (&class, accent)) in fifths.iter().zip(accents).enumerate() {
            assert_eq!(circle_position(class), step);
            assert_eq!(hex(chord_lights(class)[0]), accent, "root {class}");
        }
        // On C: red root, peach next fifth, their mix, maroon previous fifth, yellow after next.
        let [root, next, mix, previous, after] = chord_lights(0).map(hex);
        assert_eq!(
            [root, next, previous, after],
            ["#f38ba8", "#fab387", "#eba0ac", "#f9e2af"]
        );
        // The mix sits halfway, as 0.1's bridge sits between peach and pink.
        assert_eq!(mix, hex(lerp_color(CIRCLE[0], CIRCLE[1], 0.5)));
        // Round the circle's end: F wraps to C and G.
        let on_f = chord_lights(5).map(hex);
        assert_eq!(
            [&on_f[0], &on_f[1], &on_f[3], &on_f[4]],
            ["#eba0ac", "#f38ba8", "#f5c2e7", "#fab387"]
        );
    }

    #[test]
    fn colours_ease_to_the_chord_over_two_and_a_half_seconds_and_stay_off_by_default() {
        let distance = |a: [Color; 5], b: [Color; 5]| {
            a.iter()
                .zip(&b)
                .map(|(a, b)| {
                    (a.r - b.r)
                        .abs()
                        .max((a.g - b.g).abs())
                        .max((a.b - b.b).abs())
                })
                .fold(0.0, f32::max)
        };
        let zero = [0.0; MID_DETAIL];
        let mut state = HaloState::default();
        // The frame after `seconds` of 16 ms frames.
        let frames = |state: &mut HaloState, seconds: f32, chroma: Option<&[f32; 12]>| {
            let mut frame = None;
            for _ in 0..(seconds / 0.016).round() as usize {
                frame = Some(state.advance(0.016, [0.0; 3], zero, chroma));
            }
            frame.unwrap()
        };
        let lights = |frame: Frame| {
            let params = HaloParams {
                bounds: Rectangle::new(iced::Point::ORIGIN, iced::Size::new(10.0, 10.0)),
                frame,
                lava: false,
                mouth: MOUTH_STACKED,
                soft_sparks: false,
                sparks: Vec::new(),
            };
            params.uniforms(1.0).lights
        };
        // 0.1's uniforms, as they were written before chord colours.
        let classic = LIGHTS.map(|(color, alpha)| {
            let [r, g, b, _] = color_to_rgba(color);
            [r, g, b, alpha]
        });
        let off = LIGHTS.map(|(color, _)| color);
        // Off: exactly 0.1's colours, whatever plays.
        let a_major = chroma_of(&[(9, 1.0), (1, 1.0), (4, 1.0)]);
        assert_eq!(lights(frames(&mut state, 1.0, None)), classic);
        // On but silent: still 0.1's colours.
        assert_eq!(frames(&mut state, 1.0, Some(&[0.0; 12])).lights, off);
        // A chord: the colours start from 0.1's and ease toward A's.
        let target = chord_lights(9);
        let start = distance(off, target);
        let halfway = distance(frames(&mut state, 1.0, Some(&a_major)).lights, target);
        let there = frames(&mut state, 1.5, Some(&a_major));
        let left = distance(there.lights, target);
        assert!(halfway > 0.1 * start, "{halfway} of {start} after 1 s");
        assert!(left < 0.06 * start, "{left} of {start} after 2.5 s");
        // The alphas never move: they are 0.1's peaks.
        let alphas = lights(there).map(|light| light[3]);
        assert_eq!(alphas, LIGHTS.map(|(_, alpha)| alpha));
        // Turned off, it is 0.1 again at once.
        assert_eq!(lights(frames(&mut state, 0.016, None)), classic);
    }
}
