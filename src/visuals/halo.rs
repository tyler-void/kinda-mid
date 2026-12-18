// SPDX-License-Identifier: GPL-3.0-or-later
//! The Halo backdrop behind the main window's visuals, drawn as one full-window quad under a
//! fixed grain. Each part of the music moves its own layer, always the same way: the layer
//! drifts on its own clock and the music only changes how big, bright or bent it is.
//! - bass: the lights (or the lava lamp's wax) swell;
//! - mids: taut strings, each a little spectrum of its slice of the mids, leap and spring back;
//! - treble: rising motes fade in and twinkle.

use crate::util::color::color_to_rgba;
use crate::visuals::registry::VisualContent;
use crate::visuals::render::common::{RenderPipelineSpec, create_render_pipeline};
use iced::advanced::widget::Widget;
use iced::{Color, Element, Rectangle};
use std::cell::RefCell;
use std::time::Instant;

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
/// Dimmer than a web page's Halo: here the lights sit behind curves that must stay readable.
const BRIGHTNESS: f32 = 0.42;
const GRAIN: f32 = 0.05;
// Each band's envelope rises quickly and falls back slowly, so the room breathes with the music.
const ATTACK_S: f32 = 0.04;
const RELEASE_S: [f32; 3] = [0.45, 0.3, 0.4];
/// The strings' and motes' colours, cold to hot: ink-muted, lavender, mauve, spark teal.
const CONTOURS: [Color; 4] = [
    Color::from_rgb8(108, 112, 134),
    Color::from_rgb8(180, 190, 254),
    Color::from_rgb8(203, 166, 247),
    Color::from_rgb8(148, 226, 213),
];

use crate::visuals::spectrum::state::MID_DETAIL;

/// The strings the mids play; each shows `POINTS` of its own slice of the mids.
pub const STRINGS: usize = 8;
const POINTS: usize = MID_DETAIL / STRINGS;
// Each string's own pitch (Hz), so neighbours never move in lockstep: quick, like a pulse.
const STRING_HZ: [f32; STRINGS] = [3.1, 4.3, 3.6, 4.9, 3.4, 4.6, 3.9, 4.1];
// Below 1, so a point overshoots and settles back within about half a second.
const STRING_DAMPING: f32 = 0.3;
// A point whose level rises is also plucked, so onsets leap.
const PLUCK: f32 = 9.0;

/// One string as a damped spring: bend (fraction of its reach) and how fast it is moving.
#[derive(Clone, Copy, Default)]
struct Spring {
    bend: f32,
    speed: f32,
}

impl Spring {
    // Semi-implicit Euler in small steps: stable at any frame rate.
    fn step(&mut self, target: f32, hz: f32, dt: f32) {
        const STEP: f32 = 1.0 / 240.0;
        let omega = std::f32::consts::TAU * hz;
        let mut left = dt;
        while left > 0.0 {
            let h = left.min(STEP);
            let pull =
                omega * omega * (target - self.bend) - 2.0 * STRING_DAMPING * omega * self.speed;
            self.speed += pull * h;
            self.bend += self.speed * h;
            left -= h;
        }
    }
}

pub struct HaloState {
    start: Instant,
    last: Option<Instant>,
    // Bass, mid and treble envelopes, 0..1.
    energy: [f32; 3],
    strings: [Spring; MID_DETAIL],
    targets: [f32; MID_DETAIL],
}

impl Default for HaloState {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            last: None,
            energy: [0.0; 3],
            strings: [Spring::default(); MID_DETAIL],
            targets: [0.0; MID_DETAIL],
        }
    }
}

/// What one frame of the backdrop needs from the music.
struct Frame {
    time: f32,
    energy: [f32; 3],
    strings: [f32; MID_DETAIL],
}

impl HaloState {
    // Moves each band's envelope toward its level (0..1) and the strings after the mids.
    fn advance(&mut self, now: Instant, voices: [f32; 3], detail: [f32; MID_DETAIL]) -> Frame {
        let dt = self
            .last
            .map_or(0.0, |last| now.duration_since(last).as_secs_f32())
            .min(0.25);
        self.last = Some(now);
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
        Frame {
            time: now.duration_since(self.start).as_secs_f32(),
            energy: self.energy,
            strings: self.strings.map(|string| string.bend),
        }
    }
}

fn follow(current: f32, target: f32, dt: f32, release: f32) -> f32 {
    let tau = if target > current { ATTACK_S } else { release };
    current + (target - current) * (1.0 - (-dt / tau).exp())
}

struct Halo<'a> {
    state: &'a RefCell<HaloState>,
    spectrum: Option<&'a VisualContent>,
    lava: bool,
}

/// The backdrop, sized to fill; `spectrum` drives the bass pulse when it is shown, and `lava`
/// draws the lights as merging metaballs instead of soft glows.
pub(crate) fn halo<'a, M: 'a>(
    state: &'a RefCell<HaloState>,
    spectrum: Option<&'a VisualContent>,
    lava: bool,
) -> Element<'a, M> {
    Element::new(Halo {
        state,
        spectrum,
        lava,
    })
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for Halo<'_> {
    crate::macros::widget_method!(layout
        iced::Size::new(iced::Length::Fill, iced::Length::Fill)
    );

    crate::macros::widget_method!(draw this; _, renderer, _, _, layout, _, _ => {
        use iced_wgpu::primitive::Renderer as _;
        let (voices, detail) = match this.spectrum {
            Some(VisualContent::Spectrum(state)) => {
                let state = state.borrow();
                (state.voices(), state.mid_detail())
            }
            _ => ([0.0; 3], [0.0; MID_DETAIL]),
        };
        let now = Instant::now();
        let Frame { time, energy, strings } = this.state.borrow_mut().advance(now, voices, detail);
        let bounds = layout.bounds();
        let lava = this.lava;
        renderer.draw_primitive(bounds, HaloParams { bounds, time, energy, strings, lava });
    });
}

#[derive(Debug, Clone)]
pub struct HaloParams {
    bounds: Rectangle,
    time: f32,
    // Bass, mid and treble envelopes.
    energy: [f32; 3],
    strings: [f32; MID_DETAIL],
    lava: bool,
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
}

impl HaloParams {
    fn uniforms(&self, scale: f32) -> Uniforms {
        Uniforms {
            ground: color_to_rgba(GROUND),
            lights: LIGHTS.map(|(color, alpha)| {
                let [r, g, b, _] = color_to_rgba(color);
                [r, g, b, alpha]
            }),
            motion: [self.time, self.energy[0], BRIGHTNESS, GRAIN],
            size: [
                self.bounds.width * scale,
                self.bounds.height * scale,
                if self.lava { 1.0 } else { 0.0 },
                0.0,
            ],
            voices: [self.energy[1], self.energy[2], 0.0, 0.0],
            contours: CONTOURS.map(color_to_rgba),
            strings: std::array::from_fn(|i| std::array::from_fn(|j| self.strings[i * 4 + j])),
        }
    }
}

pub struct HaloPipeline {
    pipeline: wgpu::RenderPipeline,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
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
        }
    }
}

impl iced_wgpu::primitive::Primitive for HaloParams {
    type Pipeline = HaloPipeline;

    fn prepare(
        &self,
        pipeline: &mut Self::Pipeline,
        _device: &wgpu::Device,
        queue: &wgpu::Queue,
        _bounds: &Rectangle,
        viewport: &iced::advanced::graphics::Viewport,
    ) {
        let uniforms = self.uniforms(viewport.scale_factor() as f32);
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
    use std::time::Duration;

    #[test]
    fn halo_shader_parses_and_validates() {
        crate::visuals::render::common::shader_module(include_str!("render/shaders/halo.wgsl"));
    }

    #[test]
    fn uniforms_match_the_shader_layout() {
        // ground + 5 lights + motion + size + voices + 4 colours + 32 string blocks, each a vec4.
        assert_eq!(size_of::<Uniforms>(), (13 + MID_DETAIL / 4) * 16);
    }

    #[test]
    fn bass_envelope_rises_fast_and_falls_slowly() {
        let mut state = HaloState::default();
        let t0 = Instant::now();
        state.advance(t0, [0.0; 3], [0.0; MID_DETAIL]);
        let [up, ..] = state
            .advance(
                t0 + Duration::from_millis(50),
                [1.0, 0.0, 0.0],
                [0.0; MID_DETAIL],
            )
            .energy;
        assert!(up > 0.6, "{up}");
        let [down, ..] = state
            .advance(t0 + Duration::from_millis(100), [0.0; 3], [0.0; MID_DETAIL])
            .energy;
        assert!(down > 0.5 * up, "{down} vs {up}");
        // A stalled frame is capped, so the first frame after a pause cannot jump.
        let [after_pause, ..] = state
            .advance(t0 + Duration::from_secs(30), [1.0; 3], [0.0; MID_DETAIL])
            .energy;
        assert!(after_pause < 1.0);
    }

    #[test]
    fn strings_leap_with_their_slice_and_spring_back_straight() {
        let mut state = HaloState::default();
        let mut now = Instant::now();
        state.advance(now, [0.0; 3], [0.0; MID_DETAIL]);
        let mut frame = |state: &mut HaloState, detail: [f32; MID_DETAIL]| {
            now += Duration::from_millis(16);
            state.advance(now, [0.0; 3], detail).strings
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
}
