// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Maika Namuo

//! Offscreen render targets for passes that draw into their own texture before the frame:
//! a sized target, a ping-pong pair for feedback effects (each frame reads the last one and
//! writes the other), and a coverage pass that rasterises a path's segments as their union.
//!
//! Drawing a translucent path one segment at a time compounds wherever segments overlap (at
//! every joint, and everywhere when a wide stroke has short segments). The coverage pass draws
//! each segment's coverage with `max` blending instead, so the target holds the union of the
//! stroke, and a later pass composites it once. It suits any path, x-monotonic or not.

use bytemuck::{Pod, Zeroable};
use iced::Size;

use crate::visuals::render::common::{RenderPipelineSpec, begin_pass, create_render_pipeline};

/// Usage of a target that is drawn into and then sampled.
const TARGET_USAGE: wgpu::TextureUsages =
    wgpu::TextureUsages::RENDER_ATTACHMENT.union(wgpu::TextureUsages::TEXTURE_BINDING);

/// The texel size of a target covering `frame` (logical pixels) at `1 / divisor` of its
/// physical resolution, at least one texel and at most `max` per side.
pub(in crate::visuals) fn target_size(frame: Size, scale: f32, divisor: f32, max: u32) -> [u32; 2] {
    [frame.width, frame.height].map(|side| {
        let texels = (side.max(0.0) * scale / divisor.max(1.0)).ceil();
        (texels as u32).clamp(1, max.max(1))
    })
}

/// A texture drawn into by one pass and sampled by later ones.
pub(in crate::visuals) struct RenderTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
}

impl RenderTarget {
    /// A new target; wgpu zero-initialises it, so it starts transparent.
    pub(in crate::visuals) fn new(
        device: &wgpu::Device,
        label: &'static str,
        [width, height]: [u32; 2],
        format: wgpu::TextureFormat,
    ) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: TARGET_USAGE,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        Self { texture, view }
    }

    pub(in crate::visuals) fn view(&self) -> &wgpu::TextureView {
        &self.view
    }

    pub(in crate::visuals) fn size(&self) -> [u32; 2] {
        [self.texture.width(), self.texture.height()]
    }
}

/// Two targets of one size for a feedback effect: each frame reads the one written last and
/// writes the other.
pub(in crate::visuals) struct PingPong {
    targets: [RenderTarget; 2],
    // The index written last.
    current: usize,
}

impl PingPong {
    pub(in crate::visuals) fn new(
        device: &wgpu::Device,
        label: &'static str,
        size: [u32; 2],
        format: wgpu::TextureFormat,
    ) -> Self {
        Self {
            targets: std::array::from_fn(|_| RenderTarget::new(device, label, size, format)),
            current: 0,
        }
    }

    pub(in crate::visuals) fn targets(&self) -> &[RenderTarget; 2] {
        &self.targets
    }

    pub(in crate::visuals) fn size(&self) -> [u32; 2] {
        self.targets[0].size()
    }

    /// The index written last: what to show.
    pub(in crate::visuals) fn current(&self) -> usize {
        self.current
    }

    /// Starts a frame: returns the index to read (the one written last) and flips, so the
    /// other one is written and becomes `current`.
    pub(in crate::visuals) fn flip(&mut self) -> usize {
        let read = self.current;
        self.current = 1 - read;
        read
    }
}

/// One segment of a path in a coverage target, in texels from its top left.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable, PartialEq)]
pub(in crate::visuals) struct CoverageSegment {
    pub(in crate::visuals) p0: [f32; 2],
    pub(in crate::visuals) p1: [f32; 2],
    /// The stroke's half width and its halo's Gaussian sigma (texels; 0 gives no halo), and a
    /// weight (0..1) that scales both.
    pub(in crate::visuals) params: [f32; 4],
}

impl CoverageSegment {
    pub(in crate::visuals) fn new(
        p0: (f32, f32),
        p1: (f32, f32),
        half_width: f32,
        sigma: f32,
        weight: f32,
    ) -> Self {
        Self {
            p0: [p0.0, p0.1],
            p1: [p1.0, p1.1],
            params: [
                half_width.max(0.0),
                sigma.max(0.0),
                weight.clamp(0.0, 1.0),
                0.0,
            ],
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CoverageUniforms {
    // Target size in texels.
    size: [f32; 4],
}

/// The format a coverage target must have: red is the stroke's antialiased coverage, green
/// its Gaussian halo (the stroke blurred), both the union over every segment.
pub(in crate::visuals) const COVERAGE_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;

/// Draws path segments into a coverage target as their union (`max` blending).
pub(in crate::visuals) struct CoveragePass {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

/// One coverage target's segments and uniforms, refilled every frame.
pub(in crate::visuals) struct CoverageBatch {
    instances: wgpu::Buffer,
    count: u32,
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

impl CoveragePass {
    pub(in crate::visuals) fn new(device: &wgpu::Device) -> Self {
        const LABEL: &str = "Coverage pass";
        const ATTRS: [wgpu::VertexAttribute; 3] =
            wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x2, 2 => Float32x4];
        let shader = device.create_shader_module(wgpu::include_wgsl!("shaders/coverage.wgsl"));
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
        // The union: each texel keeps the most any segment covers it.
        let max = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Max,
        };
        let pipeline = create_render_pipeline(
            device,
            COVERAGE_FORMAT,
            RenderPipelineSpec {
                label: LABEL,
                shader: &shader,
                vertex_entry: "vs_main",
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                fragment_entry: "fs_main",
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: size_of::<CoverageSegment>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &ATTRS,
                }],
                bind_group_layouts: &[&layout],
                blend: Some(wgpu::BlendState {
                    color: max,
                    alpha: max,
                }),
                write_mask: wgpu::ColorWrites::RED | wgpu::ColorWrites::GREEN,
            },
        );
        Self { pipeline, layout }
    }

    pub(in crate::visuals) fn batch(&self, device: &wgpu::Device) -> CoverageBatch {
        const LABEL: &str = "Coverage batch";
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(LABEL),
            size: size_of::<CoverageUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(LABEL),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            }],
        });
        CoverageBatch {
            instances: instance_buffer(device, 1),
            count: 0,
            uniforms,
            bind_group,
        }
    }

    /// Clears `target` and draws the batch's segments into it.
    pub(in crate::visuals) fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &RenderTarget,
        batch: &CoverageBatch,
    ) {
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let mut pass = begin_pass(encoder, target.view(), None, "Coverage pass", clear);
        if batch.count > 0 {
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &batch.bind_group, &[]);
            pass.set_vertex_buffer(0, batch.instances.slice(..));
            pass.draw(0..4, 0..batch.count);
        }
    }
}

impl CoverageBatch {
    /// Uploads `segments` for a target of `size` texels.
    pub(in crate::visuals) fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: [u32; 2],
        segments: &[CoverageSegment],
    ) {
        let uniforms = CoverageUniforms {
            size: [size[0] as f32, size[1] as f32, 0.0, 0.0],
        };
        queue.write_buffer(&self.uniforms, 0, bytemuck::bytes_of(&uniforms));
        let needed = segments.len().max(1).next_power_of_two();
        let capacity = self.instances.size() as usize / size_of::<CoverageSegment>();
        if needed > capacity || capacity > needed * 4 {
            self.instances = instance_buffer(device, needed);
        }
        self.count = segments.len() as u32;
        if !segments.is_empty() {
            queue.write_buffer(&self.instances, 0, bytemuck::cast_slice(segments));
        }
    }
}

fn instance_buffer(device: &wgpu::Device, segments: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Coverage segments"),
        size: (segments * size_of::<CoverageSegment>()) as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_shader_parses_and_validates() {
        crate::visuals::render::common::shader_module(include_str!("shaders/coverage.wgsl"));
    }

    #[test]
    fn segment_layout_matches_the_shader() {
        assert_eq!(size_of::<CoverageSegment>(), 32);
        assert_eq!(size_of::<CoverageUniforms>(), 16);
    }

    #[test]
    fn target_size_is_a_rounded_up_fraction_of_the_physical_size() {
        let frame = Size::new(1720.0, 1440.0);
        assert_eq!(target_size(frame, 1.0, 3.0, 8192), [574, 480]);
        assert_eq!(target_size(frame, 2.0, 3.0, 8192), [1147, 960]);
        // Never empty, never past the device's limit.
        assert_eq!(target_size(Size::new(0.0, 0.5), 1.0, 3.0, 8192), [1, 1]);
        assert_eq!(target_size(frame, 1.0, 1.0, 1024), [1024, 1024]);
    }

    #[test]
    fn segment_params_are_clamped() {
        let segment = CoverageSegment::new((0.0, 1.0), (2.0, 3.0), -1.0, 0.5, 2.0);
        assert_eq!(segment.p0, [0.0, 1.0]);
        assert_eq!(segment.p1, [2.0, 3.0]);
        assert_eq!(segment.params, [0.0, 0.5, 1.0, 0.0]);
    }
}
