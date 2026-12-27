//! Frosted glass: blurs what lies behind it. Where the system doesn't let the window's image be
//! read, it is a plain colour.

use iced::border::Radius;
use iced::widget::shader::{self, Viewport};
use iced::{Color, Element, Fill, Rectangle, Size, mouse, wgpu};

/// In points; the blur reaches this far around the shape.
const REACH: f32 = 28.0;
const FLOATS: usize = 16;
const SLOTS: usize = 2;

#[derive(Debug, Clone)]
pub struct Frost {
    slot: usize,
    tint: Color,
    corners: Radius,
}

impl Frost {
    /// `cover` is how much of the colour lies over the blur.
    pub fn bar(color: Color, cover: f32, corners: Radius) -> Self {
        Self {
            slot: 0,
            tint: Color { a: cover, ..color },
            corners,
        }
    }

    pub fn bubble(color: Color, cover: f32, corners: Radius) -> Self {
        Self {
            slot: 1,
            ..Self::bar(color, cover, corners)
        }
    }
}

impl<'a, M: 'a> From<Frost> for Element<'a, M> {
    fn from(frost: Frost) -> Self {
        shader::Shader::new(frost).width(Fill).height(Fill).into()
    }
}

impl<M> shader::Program<M> for Frost {
    type State = ();
    type Primitive = Frost;

    fn draw(&self, (): &(), _: mouse::Cursor, _: Rectangle) -> Frost {
        self.clone()
    }
}

/// What one shape needs, for as long as its size stays.
#[derive(Debug)]
struct Glass {
    /// The part of the window that is copied, in pixels.
    from: Rectangle<u32>,
    /// The shape itself, in pixels.
    shape: Rectangle,
    copy: wgpu::Texture,
    small: [wgpu::TextureView; 2],
    /// Each reads the image before it: the copy, then one small one, then the other.
    reads: [wgpu::BindGroup; 3],
    /// The colour alone.
    plain: wgpu::BindGroup,
}

#[derive(Debug)]
pub struct Pipeline {
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// Shrink, blur across, blur down, and the shape.
    passes: [wgpu::RenderPipeline; 4],
    numbers: [wgpu::Buffer; SLOTS],
    /// The colour alone.
    plain: [wgpu::Buffer; SLOTS],
    glass: [Option<Glass>; SLOTS],
    format: wgpu::TextureFormat,
}

impl Pipeline {
    fn texture(&self, device: &wgpu::Device, size: Size<u32>) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some("frost"),
            size: extent(size),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
    }

    fn read(
        &self,
        device: &wgpu::Device,
        numbers: &wgpu::Buffer,
        image: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frost"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: numbers.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(image),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    fn glass(
        &self,
        device: &wgpu::Device,
        slot: usize,
        from: Rectangle<u32>,
        shape: Rectangle,
    ) -> Glass {
        let view =
            |texture: &wgpu::Texture| texture.create_view(&wgpu::TextureViewDescriptor::default());
        let copy = self.texture(device, Size::new(from.width, from.height));
        let less = Size::new(from.width.div_ceil(4), from.height.div_ceil(4));
        let small = [(); 2].map(|()| view(&self.texture(device, less)));
        let numbers = &self.numbers[slot];
        let reads = [
            self.read(device, numbers, &view(&copy)),
            self.read(device, numbers, &small[0]),
            self.read(device, numbers, &small[1]),
        ];
        let plain = self.read(device, &self.plain[slot], &small[0]);
        Glass {
            plain,
            from,
            shape,
            copy,
            small,
            reads,
        }
    }
}

fn extent(size: Size<u32>) -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: size.width,
        height: size.height,
        depth_or_array_layers: 1,
    }
}

/// The pixels around a shape that lie in the window.
fn around(shape: Rectangle, reach: f32, window: Size<u32>) -> Option<Rectangle<u32>> {
    let all = Rectangle::with_size(Size::new(window.width as f32, window.height as f32));
    let part = shape.expand(reach).intersection(&all)?;
    let (x, y) = (part.x.floor() as u32, part.y.floor() as u32);
    let right = ((part.x + part.width).ceil() as u32).min(window.width);
    let bottom = ((part.y + part.height).ceil() as u32).min(window.height);
    (right > x && bottom > y).then(|| Rectangle {
        x,
        y,
        width: right - x,
        height: bottom - y,
    })
}

fn draw(
    encoder: &mut wgpu::CommandEncoder,
    target: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    draw: impl FnOnce(&mut wgpu::RenderPass<'_>),
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("frost"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: target,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: None,
        timestamp_writes: None,
        occlusion_query_set: None,
    });
    draw(&mut pass);
    pass.draw(0..3, 0..1);
}

impl shader::Primitive for Frost {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        viewport: &Viewport,
    ) {
        let scale = viewport.scale_factor();
        let shape = *bounds * scale;
        let Some(from) = around(shape, REACH * scale, viewport.physical_size()) else {
            pipeline.glass[self.slot] = None;
            return;
        };
        let glass = &mut pipeline.glass[self.slot];
        match glass {
            Some(glass) if (glass.from.width, glass.from.height) == (from.width, from.height) => {
                (glass.from, glass.shape) = (from, shape);
            }
            _ => {
                let new = pipeline.glass(device, self.slot, from, shape);
                pipeline.glass[self.slot] = Some(new);
            }
        }
        let (wide, high) = (from.width as f32, from.height as f32);
        let tint = if pipeline.format.is_srgb() {
            self.tint.into_linear()
        } else {
            [self.tint.r, self.tint.g, self.tint.b, self.tint.a]
        };
        let numbers = |cover: f32| -> Vec<u8> {
            let all: [f32; FLOATS] = [
                self.corners.top_left,
                self.corners.top_right,
                self.corners.bottom_right,
                self.corners.bottom_left,
                tint[0],
                tint[1],
                tint[2],
                cover,
                (shape.x - from.x as f32) / wide,
                (shape.y - from.y as f32) / high,
                shape.width / wide,
                shape.height / high,
                bounds.width,
                bounds.height,
                0.0,
                0.0,
            ];
            all.iter().flat_map(|value| value.to_ne_bytes()).collect()
        };
        queue.write_buffer(&pipeline.numbers[self.slot], 0, &numbers(tint[3]));
        queue.write_buffer(&pipeline.plain[self.slot], 0, &numbers(1.0));
    }

    fn render(
        &self,
        pipeline: &Pipeline,
        encoder: &mut wgpu::CommandEncoder,
        target: &wgpu::TextureView,
        clip: &Rectangle<u32>,
    ) {
        let Some(glass) = &pipeline.glass[self.slot] else {
            return;
        };
        let from = glass.from;
        let texture = target.texture();
        let readable = texture.usage().contains(wgpu::TextureUsages::COPY_SRC)
            && from.x + from.width <= texture.width()
            && from.y + from.height <= texture.height();
        if readable {
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: from.x,
                        y: from.y,
                        z: 0,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                glass.copy.as_image_copy(),
                extent(Size::new(from.width, from.height)),
            );
            let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            for (step, (read, into)) in [(0, 0), (1, 1), (2, 0)].into_iter().enumerate() {
                draw(encoder, &glass.small[into], clear, |pass| {
                    pass.set_pipeline(&pipeline.passes[step]);
                    pass.set_bind_group(0, &glass.reads[read], &[]);
                });
            }
        }
        let shape = glass.shape;
        draw(encoder, target, wgpu::LoadOp::Load, |pass| {
            pass.set_viewport(shape.x, shape.y, shape.width, shape.height, 0.0, 1.0);
            pass.set_scissor_rect(clip.x, clip.y, clip.width, clip.height);
            pass.set_pipeline(&pipeline.passes[3]);
            let read = if readable {
                &glass.reads[1]
            } else {
                &glass.plain
            };
            pass.set_bind_group(0, read, &[]);
        });
    }
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("frost"),
            source: wgpu::ShaderSource::Wgsl(include_str!("frost.wgsl").into()),
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frost"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    1,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let whole = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("frost"),
            bind_group_layouts: &[&layout],
            push_constant_ranges: &[],
        });
        let pass = |name: &str| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(name),
                layout: Some(&whole),
                vertex: wgpu::VertexState {
                    module: &module,
                    entry_point: Some("vs_main"),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &module,
                    entry_point: Some(name),
                    compilation_options: wgpu::PipelineCompilationOptions::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: (name == "fs_main").then_some(wgpu::BlendState::ALPHA_BLENDING),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview: None,
                cache: None,
            })
        };
        let buffer = |()| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("frost"),
                size: (FLOATS * 4) as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        Self {
            sampler: device.create_sampler(&wgpu::SamplerDescriptor {
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..wgpu::SamplerDescriptor::default()
            }),
            passes: ["fs_shrink", "fs_across", "fs_down", "fs_main"].map(pass),
            numbers: [(); SLOTS].map(buffer),
            plain: [(); SLOTS].map(buffer),
            glass: [const { None }; SLOTS],
            layout,
            format,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copy_stays_within_the_window() {
        let window = Size::new(200, 100);
        let bar = Rectangle::new(iced::Point::new(10.5, 80.0), Size::new(189.5, 20.0));
        let part = around(bar, 8.0, window).unwrap();
        assert_eq!((part.x, part.y, part.width, part.height), (2, 72, 198, 28));
        let gone = Rectangle::new(iced::Point::new(0.0, 300.0), Size::new(10.0, 10.0));
        assert!(around(gone, 8.0, window).is_none());
    }
}
