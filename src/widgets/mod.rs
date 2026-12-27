//! Widgets iced doesn't have: they animate themselves, so pages stay simple.

use iced::wgpu;

pub mod backdrop;
pub mod blobs;
pub mod controls;
pub mod drag;
pub mod fitted;
pub mod frost;
pub mod moments;
pub mod motion;
pub mod rail;
pub mod spinner;
pub mod waveform;

/// Moves `value` towards `target`, the same on slow and fast screens.
pub fn ease(value: &mut f32, target: f32, speed: f32, seconds: f32) -> bool {
    *value += (target - *value) * (1.0 - (-speed * seconds).exp());
    if (target - *value).abs() < 0.002 {
        *value = target;
    }
    *value != target
}

/// A shader that fills its bounds, with the entry points `vs_main` and `fs_main`.
fn shapes(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    name: &str,
    source: &str,
) -> wgpu::RenderPipeline {
    let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(name),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(name),
        layout: None,
        vertex: wgpu::VertexState {
            module: &module,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        fragment: Some(wgpu::FragmentState {
            module: &module,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        multiview: None,
        cache: None,
    })
}

/// Room for a shader's numbers.
fn uniforms(
    device: &wgpu::Device,
    pipeline: &wgpu::RenderPipeline,
    floats: usize,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: (floats * 4) as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout: &pipeline.get_bind_group_layout(0),
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffer.as_entire_binding(),
        }],
    });
    (buffer, group)
}
