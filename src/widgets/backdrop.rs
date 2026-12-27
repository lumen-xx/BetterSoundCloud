//! What lies behind the pages, drawn on the graphics card.

use iced::widget::shader::{self, Viewport};
use iced::{Color, Element, Fill, Rectangle, mouse, wgpu};

use crate::store::Backdrop;

const FLOATS: usize = 8 + 12;
/// The pages, the veil over a changing page, and one preview per backdrop.
const SLOTS: usize = 2 + Backdrop::ALL.len();
/// The height the patterns are made for.
const HEIGHT: f32 = 700.0;

#[derive(Debug, Clone)]
pub struct Scenery {
    pub style: Backdrop,
    pub colors: [Color; 3],
    pub alpha: f32,
    pub radius: f32,
    /// Several are on screen at once, each with a place of its own.
    slot: usize,
}

impl Scenery {
    pub fn page<'a, M: 'a>(style: Backdrop, colors: [Color; 3]) -> Element<'a, M> {
        Self::view(style, colors, 1.0, 11.0, 0)
    }

    /// The same picture over the page: as it fades out, the page fades in.
    pub fn veil<'a, M: 'a>(style: Backdrop, colors: [Color; 3], alpha: f32) -> Element<'a, M> {
        Self::view(style, colors, alpha, 11.0, 1)
    }

    pub fn preview<'a, M: 'a>(style: Backdrop, colors: [Color; 3]) -> Element<'a, M> {
        Self::view(style, colors, 1.0, 7.0, 2 + style as usize)
    }

    fn view<'a, M: 'a>(
        style: Backdrop,
        colors: [Color; 3],
        alpha: f32,
        radius: f32,
        slot: usize,
    ) -> Element<'a, M> {
        let scenery = Self {
            style,
            colors,
            alpha,
            radius,
            slot,
        };
        iced::widget::shader(scenery)
            .width(Fill)
            .height(Fill)
            .into()
    }

    fn uniforms(&self, bounds: &Rectangle, linear: bool) -> Vec<u8> {
        let page = self.slot < 2;
        let unit = if page { HEIGHT } else { bounds.height * 1.15 };
        let mut all = vec![
            bounds.width.max(1.0),
            bounds.height.max(1.0),
            self.radius,
            self.alpha,
            f32::from(self.style as u8),
            f32::from(linear),
            f32::from(page),
            unit.max(1.0),
        ];
        for color in self.colors {
            all.extend([color.r, color.g, color.b, 1.0]);
        }
        debug_assert_eq!(all.len(), FLOATS);
        all.iter().flat_map(|value| value.to_ne_bytes()).collect()
    }
}

impl<M> shader::Program<M> for Scenery {
    type State = ();
    type Primitive = Scenery;

    fn draw(&self, (): &(), _: mouse::Cursor, _: Rectangle) -> Scenery {
        self.clone()
    }
}

#[derive(Debug)]
pub struct Pipeline {
    pipeline: wgpu::RenderPipeline,
    slots: Vec<(wgpu::Buffer, wgpu::BindGroup)>,
    linear: bool,
}

impl shader::Primitive for Scenery {
    type Pipeline = Pipeline;

    fn prepare(
        &self,
        pipeline: &mut Pipeline,
        _: &wgpu::Device,
        queue: &wgpu::Queue,
        bounds: &Rectangle,
        _: &Viewport,
    ) {
        let values = self.uniforms(bounds, pipeline.linear);
        queue.write_buffer(&pipeline.slots[self.slot].0, 0, &values);
    }

    fn draw(&self, pipeline: &Pipeline, pass: &mut wgpu::RenderPass<'_>) -> bool {
        pass.set_pipeline(&pipeline.pipeline);
        pass.set_bind_group(0, &pipeline.slots[self.slot].1, &[]);
        pass.draw(0..3, 0..1);
        true
    }
}

impl shader::Pipeline for Pipeline {
    fn new(device: &wgpu::Device, _: &wgpu::Queue, format: wgpu::TextureFormat) -> Self {
        let source = include_str!("backdrop.wgsl");
        let pipeline = super::shapes(device, format, "backdrop", source);
        let slots = (0..SLOTS)
            .map(|_| super::uniforms(device, &pipeline, FLOATS))
            .collect();
        Self {
            pipeline,
            slots,
            linear: format.is_srgb(),
        }
    }
}
