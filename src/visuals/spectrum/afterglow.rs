// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

//! Afterglow: the spectrum line's last few seconds rise into the sky above it as soft light.
//!
//! Every frame the line is drawn into an exposure buffer at a third of the view's resolution
//! (pink at 8.5%, 10 px wide, over a mauve halo). The buffer moves up 82 px a second, sways a
//! little sideways, fades with a 2.6 s time constant and is resampled, so it diffuses like
//! smoke. It is screened over the frame at 90%, under the spectrum's fill and line, and fades
//! out over the 140 px above the spectrum's floor. Lengths are in pixels of the design's
//! 1440-px-tall reference window, scaled by the spectrum's height (in the stacked layout the
//! spectrum spans the window).
//!
//! The passes follow the design prototype's canvas code: the buffer is redrawn from the last
//! one as two half-strength copies 0.3 texel either side, then the line is stroked over it.

use iced::{Color, Point, Rectangle, Size};
use std::collections::HashMap;
use std::f32::consts::TAU;
use std::time::{Duration, Instant};

use super::render::{cartesian_to_normalized, normalized_to_cartesian};
use crate::util::color::color_to_rgba;
use crate::visuals::render::common::{
    QuarterTurn, RenderPipelineSpec, begin_pass, create_render_pipeline,
};
use crate::visuals::render::offscreen::{
    COVERAGE_FORMAT, CoverageBatch, CoveragePass, CoverageSegment, PingPong, RenderTarget,
    target_size,
};

/// The design's reference window is 1440 px tall; its lengths scale with the view's height.
const REFERENCE_HEIGHT: f32 = 1440.0;
/// The exposure buffer's resolution, as a fraction of the view's.
const DIVISOR: f32 = 3.0;
const EXPOSURE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
const PINK: Color = Color::from_rgb8(0xF5, 0xC2, 0xE7);
const MAUVE: Color = Color::from_rgb8(0xCB, 0xA6, 0xF7);
/// The stroke deposited each frame (reference pixels wide) and its alpha.
const STROKE_WIDTH: f32 = 10.0;
const STROKE_ALPHA: f32 = 0.085;
/// The mauve halo under the stroke: a share of the stroke's alpha, blurred over 2 texels
/// (a canvas `shadowBlur` of 2 in the buffer, a Gaussian sigma of 1 texel).
const HALO_ALPHA: f32 = 0.6;
const HALO_SIGMA: f32 = 1.0;
/// How fast the buffer rises (reference pixels a second) and fades (seconds).
const RISE: f32 = 82.0;
const TIME_CONSTANT: f32 = 2.6;
/// The sideways sway: a shift of up to 0.3 reference pixels a frame, at 1.7 Hz.
const SWAY: f32 = 0.3;
const SWAY_HZ: f32 = 1.7;
/// The two half copies' offset either side when the buffer is resampled (texels).
const SPREAD: f32 = 0.3;
/// The screen blend's strength over the frame.
const STRENGTH: f32 = 0.9;
/// The per-frame amounts above are for 60 frames a second; other rates deposit and sway as
/// much per second.
const REFERENCE_FPS: f32 = 60.0;
/// A stall longer than this deposits and sways no more than this much.
const MAX_FRAME: f32 = 0.1;
/// The line exposes nothing at the floor and fully this far (of the plot's height) above it,
/// so silence, where the line rests on the floor, leaves the sky dark.
const FLOOR_GATE: f32 = 0.03;
/// How long the sky may still glow after the line last left the floor: by then it has faded
/// below one level of an 8-bit display.
pub(super) const HOLD: Duration = Duration::from_secs(13);

/// One frame's motion and deposit.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Step {
    // How far the content moves (texels; y < 0 is up).
    shift: [f32; 2],
    // What each half copy keeps of the last frame.
    keep: f32,
    // The stroke's and the halo's alpha this frame.
    deposit: [f32; 2],
}

/// The step after `dt` seconds, for a buffer with `texels_per_ref` texels per reference pixel;
/// advances the sway's `phase` (radians).
fn step(dt: f32, phase: &mut f32, texels_per_ref: f32) -> Step {
    let dt = if dt.is_finite() { dt.max(0.0) } else { 0.0 };
    let frames = dt.min(MAX_FRAME) * REFERENCE_FPS;
    *phase = (*phase + dt * SWAY_HZ * TAU) % TAU;
    let sway = SWAY * frames * phase.sin();
    let per_frame = |alpha: f32| 1.0 - (1.0 - alpha).powf(frames);
    Step {
        shift: [sway * texels_per_ref, -RISE * dt.min(60.0) * texels_per_ref],
        keep: 0.5 * (-dt / TIME_CONSTANT).exp(),
        deposit: [
            per_frame(STROKE_ALPHA),
            per_frame(STROKE_ALPHA * HALO_ALPHA),
        ],
    }
}

/// How strongly the line exposes at `level` (0 at the floor, 1 at the top).
fn exposure(level: f32) -> f32 {
    let t = (level / FLOOR_GATE).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What the spectrum draws its afterglow from this frame.
pub(super) struct Line<'a> {
    /// The screen bounds and the unturned frame inside them (logical pixels).
    pub(super) bounds: Rectangle,
    pub(super) frame: Rectangle,
    /// The plot inside the frame: its bottom edge is the level floor.
    pub(super) plot: Rectangle,
    /// The line, in the frame's logical pixels.
    pub(super) points: &'a [(f32, f32)],
    pub(super) turn: QuarterTurn,
    pub(super) scale: f32,
}

impl Line<'_> {
    /// One reference pixel in logical pixels: the spectrum's height stands for the window's.
    fn reference(&self) -> f32 {
        self.bounds.height / REFERENCE_HEIGHT
    }
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct AdvectUniforms {
    motion: [f32; 4],
    deposit: [f32; 4],
    stroke: [f32; 4],
    halo: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct CompositeUniforms {
    params: [f32; 4],
    fade: [f32; 4],
}

/// One spectrum's buffers.
struct Layer {
    exposure: PingPong,
    coverage: RenderTarget,
    batch: CoverageBatch,
    advect_uniforms: wgpu::Buffer,
    composite_uniforms: wgpu::Buffer,
    // Each reads the exposure target of its index.
    advect: [wgpu::BindGroup; 2],
    composite: [wgpu::BindGroup; 2],
    // The index read this frame.
    read: usize,
    clock: Option<Instant>,
    phase: f32,
    // The spectrum's bounds in physical pixels.
    viewport: Rectangle,
    last_used: u64,
}

pub(super) struct Afterglow {
    coverage: CoveragePass,
    advect: wgpu::RenderPipeline,
    composite: wgpu::RenderPipeline,
    advect_layout: wgpu::BindGroupLayout,
    composite_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    layers: HashMap<u64, Layer>,
    frame: u64,
    segments: Vec<CoverageSegment>,
}

fn uniform_buffer(device: &wgpu::Device, label: &'static str, size: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: size as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

impl Afterglow {
    pub(super) fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        const LABEL: &str = "Spectrum afterglow";
        let shader =
            device.create_shader_module(wgpu::include_wgsl!("../render/shaders/afterglow.wgsl"));
        let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty,
            count: None,
        };
        let uniform = wgpu::BindingType::Buffer {
            ty: wgpu::BufferBindingType::Uniform,
            has_dynamic_offset: false,
            min_binding_size: None,
        };
        let texture = wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let sampler = wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering);
        let fragment = wgpu::ShaderStages::FRAGMENT;
        let advect_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(LABEL),
            entries: &[
                entry(0, fragment, uniform),
                entry(1, fragment, texture),
                entry(2, fragment, texture),
                entry(3, fragment, sampler),
            ],
        });
        let composite_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some(LABEL),
            entries: &[
                entry(1, fragment, texture),
                entry(3, fragment, sampler),
                entry(4, wgpu::ShaderStages::VERTEX_FRAGMENT, uniform),
            ],
        });
        let advect = create_render_pipeline(
            device,
            EXPOSURE_FORMAT,
            RenderPipelineSpec {
                label: "Spectrum afterglow advection",
                shader: &shader,
                vertex_entry: "vs_fill",
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                fragment_entry: "fs_advect",
                buffers: &[],
                bind_group_layouts: &[&advect_layout],
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            },
        );
        // Screen: the light brightens what is under it and never darkens it.
        let screen = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrc,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let composite = create_render_pipeline(
            device,
            format,
            RenderPipelineSpec {
                label: "Spectrum afterglow composite",
                shader: &shader,
                vertex_entry: "vs_composite",
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                fragment_entry: "fs_composite",
                buffers: &[],
                bind_group_layouts: &[&composite_layout],
                blend: Some(screen),
                write_mask: wgpu::ColorWrites::ALL,
            },
        );
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some(LABEL),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            coverage: CoveragePass::new(device),
            advect,
            composite,
            advect_layout,
            composite_layout,
            sampler,
            layers: HashMap::new(),
            frame: 0,
            segments: Vec::new(),
        }
    }

    fn layer(&self, device: &wgpu::Device, size: [u32; 2]) -> Layer {
        const LABEL: &str = "Spectrum afterglow";
        let exposure = PingPong::new(device, LABEL, size, EXPOSURE_FORMAT);
        let coverage = RenderTarget::new(device, LABEL, size, COVERAGE_FORMAT);
        let advect_uniforms = uniform_buffer(device, LABEL, size_of::<AdvectUniforms>());
        let composite_uniforms = uniform_buffer(device, LABEL, size_of::<CompositeUniforms>());
        let sampler = wgpu::BindingResource::Sampler(&self.sampler);
        let bind = |binding, resource| wgpu::BindGroupEntry { binding, resource };
        fn view(target: &RenderTarget) -> wgpu::BindingResource<'_> {
            wgpu::BindingResource::TextureView(target.view())
        }
        let advect = std::array::from_fn(|index| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(LABEL),
                layout: &self.advect_layout,
                entries: &[
                    bind(0, advect_uniforms.as_entire_binding()),
                    bind(1, view(&exposure.targets()[index])),
                    bind(2, view(&coverage)),
                    bind(3, sampler.clone()),
                ],
            })
        });
        let composite = std::array::from_fn(|index| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(LABEL),
                layout: &self.composite_layout,
                entries: &[
                    bind(1, view(&exposure.targets()[index])),
                    bind(3, sampler.clone()),
                    bind(4, composite_uniforms.as_entire_binding()),
                ],
            })
        });
        Layer {
            exposure,
            coverage,
            batch: self.coverage.batch(device),
            advect_uniforms,
            composite_uniforms,
            advect,
            composite,
            read: 0,
            clock: None,
            phase: 0.0,
            viewport: Rectangle::default(),
            last_used: self.frame,
        }
    }

    pub(super) fn has(&self, key: u64) -> bool {
        self.layers.contains_key(&key)
    }

    /// Moves `key`'s buffer on by the time since its last frame and uploads the line to
    /// deposit over it.
    pub(super) fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: u64,
        line: &Line<'_>,
    ) {
        let max = device.limits().max_texture_dimension_2d;
        let size = target_size(line.frame.size(), line.scale, DIVISOR, max);
        if self
            .layers
            .get(&key)
            .is_none_or(|layer| layer.exposure.size() != size)
        {
            let layer = self.layer(device, size);
            self.layers.insert(key, layer);
        }
        let frame = self.frame;
        let Some(layer) = self.layers.get_mut(&key) else {
            return;
        };
        layer.last_used = frame;
        layer.viewport = line.bounds * line.scale;

        let now = Instant::now();
        let dt = layer
            .clock
            .map_or(0.0, |clock| now.duration_since(clock).as_secs_f32());
        layer.clock = Some(now);
        let texels = Size::new(
            size[0] as f32 / line.frame.width.max(1.0),
            size[1] as f32 / line.frame.height.max(1.0),
        );
        let texels_per_ref = line.reference() * texels.height;
        let step = step(dt, &mut layer.phase, texels_per_ref);
        layer.read = layer.exposure.flip();

        let advect = AdvectUniforms {
            motion: [step.shift[0], step.shift[1], step.keep, SPREAD],
            deposit: [step.deposit[0], step.deposit[1], 0.0, 0.0],
            stroke: color_to_rgba(PINK),
            halo: color_to_rgba(MAUVE),
        };
        queue.write_buffer(&layer.advect_uniforms, 0, bytemuck::bytes_of(&advect));
        let floor = normalized_to_cartesian(line.plot, [0.0, 0.0]).1 - line.frame.y;
        let composite = CompositeUniforms {
            params: [f32::from(line.turn.turns()), STRENGTH, 0.0, 0.0],
            fade: [floor, line.reference(), line.frame.height, 0.0],
        };
        queue.write_buffer(&layer.composite_uniforms, 0, bytemuck::bytes_of(&composite));

        let half_width = 0.5 * STROKE_WIDTH * texels_per_ref;
        let to_texels = |(x, y): (f32, f32)| {
            (
                (x - line.frame.x) * texels.width,
                (y - line.frame.y) * texels.height,
            )
        };
        let level = |(x, y): (f32, f32)| cartesian_to_normalized(line.plot, Point::new(x, y))[1];
        self.segments.clear();
        self.segments
            .extend(line.points.array_windows().map(|&[p0, p1]| {
                let weight = exposure(0.5 * (level(p0) + level(p1)));
                CoverageSegment::new(to_texels(p0), to_texels(p1), half_width, HALO_SIGMA, weight)
            }));
        layer.batch.upload(device, queue, size, &self.segments);
    }

    /// Advances `key`'s buffer, then begins the pass that draws onto `target`: it screens the
    /// buffer over the frame and hands the pass to `draw`, which draws what lies over it.
    pub(super) fn render(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: &Rectangle<u32>,
        key: u64,
        draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
    ) {
        let Some(layer) = self.layers.get(&key) else {
            return;
        };
        self.coverage.encode(encoder, &layer.coverage, &layer.batch);
        let current = layer.exposure.current();
        {
            let written = layer.exposure.targets()[current].view();
            let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            let mut pass = begin_pass(encoder, written, None, "Spectrum afterglow", clear);
            pass.set_pipeline(&self.advect);
            pass.set_bind_group(0, &layer.advect[layer.read], &[]);
            pass.draw(0..4, 0..1);
        }
        let load = wgpu::LoadOp::Load;
        let mut pass = begin_pass(encoder, target, Some(clip), "Spectrum pass", load);
        let viewport = layer.viewport;
        pass.set_viewport(
            viewport.x,
            viewport.y,
            viewport.width,
            viewport.height,
            0.0,
            1.0,
        );
        pass.set_pipeline(&self.composite);
        pass.set_bind_group(0, &layer.composite[current], &[]);
        pass.draw(0..4, 0..1);
        draw(&mut pass);
    }

    // Runs after every frame, so the buffers of spectrums that stopped drawing are freed.
    pub(super) fn trim(&mut self) {
        const RETAIN_FRAMES: u64 = 256;
        self.frame = self.frame.wrapping_add(1);
        let oldest = self.frame.saturating_sub(RETAIN_FRAMES);
        self.layers.retain(|_, layer| layer.last_used >= oldest);
    }
}

/// Whether the sky may still glow, `since` the line last left the floor.
pub(super) fn glowing(lit: Option<Instant>, now: Instant) -> bool {
    lit.is_some_and(|lit| now.saturating_duration_since(lit) < HOLD)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visuals::render::common::{shader_constant, shader_module};

    const SHADER: &str = include_str!("../render/shaders/afterglow.wgsl");

    #[test]
    fn afterglow_shader_parses_and_validates() {
        let module = shader_module(SHADER);
        for (name, value) in [("FADE_ABOVE", 140.0), ("FADE_BELOW", 10.0)] {
            assert_eq!(
                shader_constant(&module, name),
                wgpu::naga::Literal::F32(value)
            );
        }
    }

    #[test]
    fn uniforms_match_the_shader_layout() {
        assert_eq!(size_of::<AdvectUniforms>(), 64);
        assert_eq!(size_of::<CompositeUniforms>(), 32);
    }

    #[test]
    fn a_second_rises_82_reference_pixels_and_fades_by_the_time_constant() {
        let texels_per_ref = 1.0 / 3.0;
        let (mut phase, mut risen, mut kept) = (0.0, 0.0, 1.0);
        for _ in 0..60 {
            let step = step(1.0 / 60.0, &mut phase, texels_per_ref);
            risen -= step.shift[1];
            kept *= 2.0 * step.keep;
        }
        assert!((risen - 82.0 / 3.0).abs() < 1e-3, "{risen}");
        assert!((kept - (-1.0 / TIME_CONSTANT).exp()).abs() < 1e-4, "{kept}");
    }

    #[test]
    fn the_deposit_and_sway_are_the_same_per_second_at_any_frame_rate() {
        let per_second = |fps: f32| {
            let mut phase = 0.0;
            let (mut clear, mut sway) = (1.0, 0.0f32);
            for _ in 0..fps as usize {
                let step = step(1.0 / fps, &mut phase, 1.0);
                clear *= 1.0 - step.deposit[0];
                sway += step.shift[0];
            }
            (1.0 - clear, sway)
        };
        let (at_60, sway_60) = per_second(60.0);
        let (at_144, sway_144) = per_second(144.0);
        // 60 frames of 8.5% each.
        assert!((at_60 - (1.0 - 0.915f32.powi(60))).abs() < 1e-4, "{at_60}");
        assert!((at_60 - at_144).abs() < 1e-4, "{at_60} vs {at_144}");
        // The sway drifts alike at both rates.
        assert!((sway_60 - sway_144).abs() < 0.5, "{sway_60} vs {sway_144}");
    }

    #[test]
    fn a_stall_neither_floods_the_sky_nor_leaves_the_old_glow() {
        let mut phase = 0.0;
        let step = step(30.0, &mut phase, 1.0 / 3.0);
        assert!(step.deposit[0] < 0.5, "{:?}", step.deposit);
        assert!(step.keep < 1e-4, "{}", step.keep);
        // The first frame moves nothing and deposits nothing.
        let first = super::step(0.0, &mut phase, 1.0 / 3.0);
        assert_eq!(first.shift[1], 0.0);
        assert_eq!(first.deposit, [0.0, 0.0]);
        assert_eq!(first.keep, 0.5);
    }

    #[test]
    fn the_line_at_the_floor_exposes_nothing() {
        assert_eq!(exposure(0.0), 0.0);
        assert_eq!(exposure(-0.4), 0.0);
        assert_eq!(exposure(FLOOR_GATE), 1.0);
        assert_eq!(exposure(0.8), 1.0);
        assert!((exposure(0.5 * FLOOR_GATE) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn the_sky_glows_for_a_while_after_the_line_leaves_the_floor() {
        let now = Instant::now();
        assert!(!glowing(None, now));
        assert!(glowing(Some(now), now + Duration::from_secs(5)));
        assert!(!glowing(Some(now), now + HOLD));
    }
}
