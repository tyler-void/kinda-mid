// SPDX-License-Identifier: GPL-3.0-or-later
//! The Halo backdrop: soft drifting lights behind the main window's visuals that swell with
//! the bass, under a fixed grain. Drawn as one full-window quad.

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
// The bass envelope rises quickly and falls back slowly, so the room breathes with the kick.
const ATTACK_S: f32 = 0.04;
const RELEASE_S: f32 = 0.45;

pub struct HaloState {
    start: Instant,
    last: Option<Instant>,
    energy: f32,
}

impl Default for HaloState {
    fn default() -> Self {
        Self {
            start: Instant::now(),
            last: None,
            energy: 0.0,
        }
    }
}

impl HaloState {
    // Moves the envelope toward `bass` (0..1) and returns the time and energy to draw.
    fn advance(&mut self, now: Instant, bass: f32) -> (f32, f32) {
        let dt = self
            .last
            .map_or(0.0, |last| now.duration_since(last).as_secs_f32())
            .min(0.25);
        self.last = Some(now);
        self.energy = follow(self.energy, bass.clamp(0.0, 1.0), dt);
        (now.duration_since(self.start).as_secs_f32(), self.energy)
    }
}

fn follow(current: f32, target: f32, dt: f32) -> f32 {
    let tau = if target > current {
        ATTACK_S
    } else {
        RELEASE_S
    };
    current + (target - current) * (1.0 - (-dt / tau).exp())
}

struct Halo<'a> {
    state: &'a RefCell<HaloState>,
    spectrum: Option<&'a VisualContent>,
}

/// The backdrop, sized to fill; `spectrum` drives the bass pulse when it is shown.
pub(crate) fn halo<'a, M: 'a>(
    state: &'a RefCell<HaloState>,
    spectrum: Option<&'a VisualContent>,
) -> Element<'a, M> {
    Element::new(Halo { state, spectrum })
}

impl<M> Widget<M, iced::Theme, iced::Renderer> for Halo<'_> {
    crate::macros::widget_method!(layout
        iced::Size::new(iced::Length::Fill, iced::Length::Fill)
    );

    crate::macros::widget_method!(draw this; _, renderer, _, _, layout, _, _ => {
        use iced_wgpu::primitive::Renderer as _;
        let bass = match this.spectrum {
            Some(VisualContent::Spectrum(state)) => state.borrow().bass(),
            _ => 0.0,
        };
        let (time, energy) = this.state.borrow_mut().advance(Instant::now(), bass);
        let bounds = layout.bounds();
        renderer.draw_primitive(bounds, HaloParams { bounds, time, energy });
    });
}

#[derive(Debug, Clone)]
pub struct HaloParams {
    bounds: Rectangle,
    time: f32,
    energy: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniforms {
    ground: [f32; 4],
    lights: [[f32; 4]; 5],
    motion: [f32; 4],
    size: [f32; 4],
}

impl HaloParams {
    fn uniforms(&self, scale: f32) -> Uniforms {
        Uniforms {
            ground: color_to_rgba(GROUND),
            lights: LIGHTS.map(|(color, alpha)| {
                let [r, g, b, _] = color_to_rgba(color);
                [r, g, b, alpha]
            }),
            motion: [self.time, self.energy, BRIGHTNESS, GRAIN],
            size: [
                self.bounds.width * scale,
                self.bounds.height * scale,
                0.0,
                0.0,
            ],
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
        // ground + 5 lights + motion + size, each a vec4<f32>.
        assert_eq!(size_of::<Uniforms>(), 8 * 16);
    }

    #[test]
    fn bass_envelope_rises_fast_and_falls_slowly() {
        let mut state = HaloState::default();
        let t0 = Instant::now();
        state.advance(t0, 0.0);
        let (_, up) = state.advance(t0 + Duration::from_millis(50), 1.0);
        assert!(up > 0.6, "{up}");
        let (_, down) = state.advance(t0 + Duration::from_millis(100), 0.0);
        assert!(down > 0.5 * up, "{down} vs {up}");
        // A stalled frame is capped, so the first frame after a pause cannot jump.
        let (_, after_pause) = state.advance(t0 + Duration::from_secs(30), 1.0);
        assert!(after_pause < 1.0);
    }
}
