//! The moving paper shapes behind the full-window player, drawn on the graphics card.

use iced::widget::shader::{self, Viewport};
use iced::{Color, Element, Fill, Point, Rectangle, mouse, wgpu};

use crate::player::BARS;
use crate::store::Scene;

const FLOATS: usize = 16 + 12 + BARS;

#[derive(Debug, Clone)]
pub struct Blobs {
    pub from: Scene,
    pub to: Scene,
    /// How far the change from one scene to the other is, from 0 to 1.
    pub blend: f32,
    pub flow: f32,
    /// Middle of the cover, for the scenes that grow out of it.
    pub center: Point,
    pub radius: f32,
    /// Dark, middle and light.
    pub colors: [Color; 3],
    pub bars: [f32; BARS],
    pub bass: f32,
}

pub fn blobs<'a, M: 'a>(blobs: Blobs) -> Element<'a, M> {
    iced::widget::shader(blobs).width(Fill).height(Fill).into()
}

impl<M> shader::Program<M> for Blobs {
    type State = ();
    type Primitive = Blobs;

    fn draw(&self, _: &(), _: mouse::Cursor, _: Rectangle) -> Blobs {
        self.clone()
    }
}

impl Blobs {
    fn uniforms(&self, bounds: &Rectangle, linear: bool) -> Vec<u8> {
        let mut all = vec![
            bounds.width,
            bounds.height.max(1.0),
            self.flow,
            f32::from(linear),
            self.center.x,
            self.center.y,
            self.radius,
            1.0,
            self.bass,
            self.bars.iter().sum::<f32>() / BARS as f32,
            self.from as u8 as f32,
            self.to as u8 as f32,
            self.blend,
            0.0,
            0.0,
            0.0,
        ];
        for color in self.colors {
            all.extend([color.r, color.g, color.b, 1.0]);
        }
        all.extend(soften(&self.bars));
        debug_assert_eq!(all.len(), FLOATS);
        all.iter().flat_map(|value| value.to_ne_bytes()).collect()
    }
}

/// Single bars would give the shapes thorns; neighbours share their loudness instead.
fn soften(bars: &[f32; BARS]) -> [f32; BARS] {
    const REACH: isize = 5;
    std::array::from_fn(|at| {
        let (mut sum, mut total) = (0.0, 0.0);
        for step in -REACH..=REACH {
            let weight = (-(step * step) as f32 / 9.0).exp();
            let place = (at as isize + step).clamp(0, BARS as isize - 1);
            sum += bars[place as usize] * weight;
            total += weight;
        }
        sum / total
    })
}

#[derive(Debug)]
pub struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
    linear: bool,
}

impl shader::Primitive for Blobs {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        _: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        _: &Viewport,
    ) {
        queue.write_buffer(&pipeline.buffer, 0, &self.uniforms(bounds, pipeline.linear));
    }

    fn draw(&self, pipeline: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        pass.set_pipeline(&pipeline.pipeline);
        pass.set_bind_group(0, &pipeline.group, &[]);
        pass.draw(0..3, 0..1);
        true
    }
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let pipeline = super::shapes(device, format, "blobs", include_str!("blobs.wgsl"));
        let (buffer, group) = super::uniforms(device, &pipeline, FLOATS);
        Self {
            pipeline,
            buffer,
            group,
            linear: format.is_srgb(),
        }
    }
}
