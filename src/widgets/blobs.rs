//! The moving paper shapes behind the full-window player, drawn on the graphics card.

use iced::widget::shader::{self, Viewport};
use iced::{Color, Element, Fill, Point, Rectangle, mouse, wgpu};

use crate::player::BARS;
use crate::store::Scene;

const DROPS: usize = 7;
const SHEETS: usize = 5;
const FLOATS: usize = 16 + 24 + 8 + 12 + BARS + DROPS * SHEETS * 4;

/// The time of the shapes, which runs faster with the music.
///
/// The graphics card counts in small numbers: hours in, a time that only grows would move the
/// shapes in coarse, uneven steps. So it gets every movement by itself, from the start again
/// whenever that looks the same.
#[derive(Debug, Clone, Copy, Default)]
pub struct Flow(f64);

impl Flow {
    pub fn go_on(&mut self, by: f32) {
        self.0 += f64::from(by);
    }

    fn within(self, speed: f64, length: f64) -> f32 {
        (self.0 * speed).rem_euclid(length) as f32
    }

    /// Like `within`, but around zero.
    fn around(self, speed: f64, length: f64) -> f32 {
        let gone = self.0 * speed;
        (gone - length * (gone / length).round()) as f32
    }

    /// For everything that swings or turns.
    fn swing(self) -> f32 {
        self.within(1.0, 2000.0 * std::f64::consts::PI)
    }

    /// How far the noise has moved at each of its three sizes, as whole cells, which repeat after
    /// 1024, and the rest. In one number the rest would lose its last digits after some days.
    fn drift(self) -> [f32; 24] {
        let gone =
            |i: usize| self.0 * [0.05, -0.035, 0.13, -0.11][i % 4] * [1.0, 2.1, 4.3][i / 4 % 3];
        std::array::from_fn(|i| {
            if i < 12 {
                gone(i).floor().rem_euclid(1024.0) as f32
            } else {
                (gone(i) - gone(i).floor()) as f32
            }
        })
    }

    /// The layers of bubbles, each with its size and speed.
    fn fall(self) -> [f32; 8] {
        std::array::from_fn(|layer| {
            let k = layer.min(4) as f64;
            self.around(0.025 + 0.014 * k, (0.44 - 0.06 * k) * 1024.0)
        })
    }
}

#[derive(Debug, Clone)]
pub struct Blobs {
    pub from: Scene,
    pub to: Scene,
    /// How far the change from one scene to the other is, from 0 to 1.
    pub blend: f32,
    pub flow: Flow,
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
            self.flow.swing(),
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
            self.flow.within(0.11, 1.0),
            self.flow.within(0.12, 1.0),
            0.0,
        ];
        all.extend(self.flow.drift());
        all.extend(self.flow.fall());
        for color in self.colors {
            all.extend([color.r, color.g, color.b, 1.0]);
        }
        let bars = soften(&self.bars);
        all.extend(bars);
        all.extend(self.drops(&bars, bounds.width / bounds.height.max(1.0)));
        debug_assert_eq!(all.len(), FLOATS);
        all.iter().flat_map(|value| value.to_ne_bytes()).collect()
    }
}

impl Blobs {
    /// The drops of lava. They are the same for every pixel, so the graphics card gets them ready.
    fn drops(&self, bars: &[f32; BARS], aspect: f32) -> Vec<f32> {
        let mut all = Vec::with_capacity(DROPS * SHEETS * 4);
        for sheet in 0..SHEETS {
            // Each sheet follows a moment later, which keeps them from being rings.
            let time = self.flow.swing() - sheet as f32 * 0.55;
            for drop in 0..DROPS {
                let n = drop as f32;
                let x = (time * (0.19 + n * 0.021) + n * 2.4).sin();
                let y = (time * (0.16 + n * 0.027) + n * 1.7).cos();
                let radius = 0.17
                    + 0.035 * (n * 3.1).sin()
                    + spectrum(bars, n / 9.0) * 0.13
                    + self.bass * 0.03;
                all.extend([
                    (0.5 + x * 0.5) * aspect,
                    0.5 + y * 0.46,
                    radius * radius,
                    0.0,
                ]);
            }
        }
        all
    }
}

/// The spectrum at 0..1 as one flowing curve, like `spectrum` in blobs.wgsl.
fn spectrum(bars: &[f32; BARS], at: f32) -> f32 {
    let x = at.clamp(0.0, 1.0) * (BARS - 1) as f32;
    let (i, f) = (x.floor() as isize, x.fract());
    let g = 1.0 - f;
    let bar = |at: isize| bars[at.clamp(0, BARS as isize - 1) as usize];
    (bar(i - 1) * g * g * g
        + bar(i) * (3.0 * f * f * f - 6.0 * f * f + 4.0)
        + bar(i + 1) * (3.0 * g * g * g - 6.0 * g * g + 4.0)
        + bar(i + 2) * f * f * f)
        / 6.0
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

#[cfg(test)]
mod tests {
    use super::*;
    use iced::Size;
    use iced::widget::shader::{Pipeline as _, Primitive as _};

    const WIDE: u32 = 320;
    const HIGH: u32 = 200;

    struct Card {
        device: wgpu::Device,
        queue: wgpu::Queue,
        pipeline: Pipeline,
        picture: wgpu::Texture,
    }

    impl Card {
        /// `None` on computers without a graphics card, like some that run the tests.
        async fn new() -> Option<Self> {
            Self::sized(WIDE, HIGH).await
        }

        async fn sized(width: u32, height: u32) -> Option<Self> {
            let instance = wgpu::Instance::default();
            let options = wgpu::RequestAdapterOptions::default();
            let adapter = instance.request_adapter(&options).await.ok()?;
            let (device, queue) = adapter.request_device(&Default::default()).await.ok()?;
            let format = wgpu::TextureFormat::Rgba8Unorm;
            let picture = device.create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            Some(Self {
                pipeline: Pipeline::new(&device, &queue, format),
                device,
                queue,
                picture,
            })
        }

        fn paint(&mut self, scene: Scene, time: f64) -> wgpu::CommandEncoder {
            let (width, height) = (self.picture.width(), self.picture.height());
            let (wide, high) = (width as f32, height as f32);
            let blobs = Blobs {
                from: scene,
                to: scene,
                blend: 1.0,
                flow: Flow(time),
                center: Point::new(wide / 2.0, high / 2.0),
                radius: high / 5.0,
                colors: crate::theme::TONES,
                bars: std::array::from_fn(|bar| 0.6 - bar as f32 * 0.008),
                bass: 0.4,
            };
            let bounds = Rectangle::with_size(Size::new(wide, high));
            let window = Viewport::with_physical_size(Size::new(width, height), 1.0);
            blobs.prepare(
                &mut self.pipeline,
                &self.device,
                &self.queue,
                &bounds,
                &window,
            );
            let mut encoder = self.device.create_command_encoder(&Default::default());
            let view = self.picture.create_view(&Default::default());
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations::default(),
                    })],
                    ..Default::default()
                });
                blobs.draw(&self.pipeline, &mut pass);
            }
            encoder
        }

        fn time(&mut self, scene: Scene, time: f64) -> f64 {
            let encoder = self.paint(scene, time);
            let begun = std::time::Instant::now();
            self.queue.submit([encoder.finish()]);
            self.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            begun.elapsed().as_secs_f64() * 1000.0
        }

        fn draw(&mut self, scene: Scene, time: f64) -> Vec<u8> {
            let mut encoder = self.paint(scene, time);
            let row = (WIDE * 4).next_multiple_of(256);
            let copy = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: None,
                size: u64::from(row * HIGH),
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let layout = wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row),
                rows_per_image: None,
            };
            encoder.copy_texture_to_buffer(
                self.picture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &copy,
                    layout,
                },
                self.picture.size(),
            );
            self.queue.submit([encoder.finish()]);
            copy.slice(..)
                .map_async(wgpu::MapMode::Read, Result::unwrap);
            self.device
                .poll(wgpu::PollType::wait_indefinitely())
                .unwrap();
            copy.slice(..).get_mapped_range().to_vec()
        }

        /// How much the picture changes from one time to the other.
        fn change(&mut self, scene: Scene, from: f64, to: f64) -> f64 {
            let (one, other) = (self.draw(scene, from), self.draw(scene, to));
            let sum: u64 = one
                .iter()
                .zip(&other)
                .map(|(a, b)| u64::from(a.abs_diff(*b)))
                .sum();
            sum as f64 / one.len() as f64
        }
    }

    #[tokio::test]
    async fn the_shapes_never_jump_when_their_time_starts_over() {
        let Some(mut card) = Card::new().await else {
            return;
        };
        let mut seams = vec![2000.0 * std::f64::consts::PI, 1.0 / 0.11, 1.0 / 0.12];
        seams.extend([0.05, 0.035, 0.13, 0.11].map(|speed| 1024.0 / speed));
        seams.extend(
            [0.0, 1.0, 2.0, 3.0, 4.0].map(|k| (0.44 - 0.06 * k) * 512.0 / (0.025 + 0.014 * k)),
        );
        for scene in Scene::ALL {
            for seam in &seams {
                let usual = card.change(scene, seam - 0.05, seam - 0.03);
                let there = card.change(scene, seam - 0.01, seam + 0.01);
                assert!(
                    there < usual * 1.6 + 0.05,
                    "{scene:?} at {seam}: {there} after {usual}"
                );
            }
        }
    }

    #[tokio::test]
    async fn after_days_the_shapes_move_as_evenly_as_at_first() {
        let Some(mut card) = Card::new().await else {
            return;
        };
        for scene in Scene::ALL {
            let steps: Vec<f64> = (0..24)
                .map(|step| {
                    let time = 500_000.0 + f64::from(step) * 0.0125;
                    card.change(scene, time, time + 0.0125)
                })
                .collect();
            let mean = steps.iter().sum::<f64>() / steps.len() as f64;
            let most = steps.iter().copied().fold(0.0, f64::max);
            assert!(mean > 0.0 && most < mean * 1.2, "{scene:?}: {steps:?}");
        }
    }

    /// Prints what the scenes cost at the size of a whole laptop screen.
    #[tokio::test]
    #[ignore = "measures the graphics card"]
    async fn speed() {
        let mut card = Card::sized(3024, 1900).await.unwrap();
        for scene in Scene::ALL {
            let mut times: Vec<f64> = (0..12)
                .map(|step| card.time(scene, 100.0 + f64::from(step) * 0.02))
                .collect();
            times.sort_by(f64::total_cmp);
            println!("SPEED {scene:?} {:.2} ms", times[times.len() / 2]);
        }
    }
}
