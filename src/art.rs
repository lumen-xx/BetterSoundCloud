//! Cover images: download, decode, a blurred version for the background, and an accent colour.

use std::collections::{HashMap, VecDeque};
use std::sync::LazyLock;

use iced::Color;
use iced::widget::image::Handle;
use image::imageops::FilterType;
use image::{DynamicImage, RgbaImage};
use tokio::sync::Semaphore;

use crate::api::model::artwork_sized;
use crate::{demo, local};

const KEPT: usize = 500;
const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;
static DOWNLOADS: LazyLock<Semaphore> = LazyLock::new(|| Semaphore::new(8));

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Size {
    Small,
    Large,
}

pub type Key = (String, Size);

#[derive(Debug, Clone)]
pub struct Art {
    pub cover: Handle,
    pub blur: Handle,
    pub accent: Color,
}

#[derive(Default)]
pub struct Gallery {
    ready: HashMap<Key, Art>,
    asked: VecDeque<Key>,
}

impl Gallery {
    pub fn get(&self, url: Option<&str>, size: Size) -> Option<&Art> {
        self.ready.get(&(url?.to_owned(), size))
    }

    /// True once per image, when it still has to be loaded.
    pub fn wants(&mut self, key: &Key) -> bool {
        if self.asked.contains(key) {
            return false;
        }
        self.asked.push_back(key.clone());
        if self.asked.len() > KEPT
            && let Some(old) = self.asked.pop_front()
        {
            self.ready.remove(&old);
        }
        true
    }

    pub fn insert(&mut self, key: Key, art: Option<Art>) {
        match art {
            Some(art) if self.asked.contains(&key) => {
                self.ready.insert(key, art);
            }
            Some(_) => {}
            None => self.asked.retain(|asked| *asked != key),
        }
    }
}

pub async fn load(http: reqwest::Client, (url, size): Key) -> Option<Art> {
    let _permit = DOWNLOADS.acquire().await.ok()?;
    let bytes = if url.starts_with("https://") {
        let sized = artwork_sized(
            &url,
            if size == Size::Large {
                "t500x500"
            } else {
                "t300x300"
            },
        );
        let response = http.get(sized).send().await.ok()?.error_for_status().ok()?;
        if response
            .content_length()
            .is_some_and(|length| length > MAX_IMAGE_BYTES as u64)
        {
            return None;
        }
        response.bytes().await.ok()?.to_vec()
    } else {
        Vec::new()
    };
    tokio::task::spawn_blocking(move || {
        let picture = if let Some(seed) = url.strip_prefix("demo:") {
            DynamicImage::ImageRgba8(demo::cover(seed.parse().ok()?))
        } else if let Some(path) = url.strip_prefix("file:") {
            image::load_from_memory(&local::cover(path.as_ref())?).ok()?
        } else {
            image::load_from_memory(&bytes).ok()?
        };
        Some(prepare(picture, size))
    })
    .await
    .ok()?
}

fn prepare(picture: DynamicImage, size: Size) -> Art {
    let edge = if size == Size::Large { 640 } else { 200 };
    if size == Size::Small {
        let cover = handle(
            picture
                .resize_to_fill(edge, edge, FilterType::Triangle)
                .to_rgba8(),
        );
        return Art {
            blur: cover.clone(),
            cover,
            accent: Color::WHITE,
        };
    }
    let cover = picture
        .resize_to_fill(edge, edge, FilterType::Triangle)
        .to_rgba8();
    let tiny = image::imageops::resize(&cover, 48, 48, FilterType::Triangle);
    let accent = accent(&tiny);
    let blur = image::imageops::blur(&tiny, 5.0);
    Art {
        cover: handle(cover),
        blur: handle(blur),
        accent,
    }
}

fn handle(picture: RgbaImage) -> Handle {
    let (width, height) = picture.dimensions();
    Handle::from_rgba(width, height, picture.into_raw())
}

/// The most colourful average hue, lifted so it reads on a dark background.
fn accent(picture: &RgbaImage) -> Color {
    let (mut sum, mut total) = ([0.0f32; 3], 0.0f32);
    for pixel in picture.pixels() {
        let rgb = [0, 1, 2].map(|channel| f32::from(pixel[channel]) / 255.0);
        let high = rgb.iter().copied().fold(0.0, f32::max);
        let low = rgb.iter().copied().fold(1.0, f32::min);
        let weight = (high - low).powi(2) + 0.0001;
        total += weight;
        for channel in 0..3 {
            sum[channel] += rgb[channel] * weight;
        }
    }
    let mean = sum.map(|value| value / total);
    let high = mean.iter().copied().fold(0.01, f32::max);
    let [r, g, b] = mean.map(|value| (value / high * 0.85 + 0.12).min(1.0));
    Color::from_rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_accent_is_bright_and_keeps_the_hue() {
        let picture = RgbaImage::from_fn(8, 8, |x, _| match x {
            0..4 => image::Rgba([10, 10, 10, 255]),
            _ => image::Rgba([90, 10, 20, 255]),
        });
        let color = accent(&picture);
        assert!(color.r > 0.9 && color.r > color.g + 0.3 && color.r > color.b + 0.3);
    }

    #[test]
    fn an_image_is_asked_for_once_unless_it_failed() {
        let mut gallery = Gallery::default();
        let key = ("https://x".to_owned(), Size::Small);
        assert!(gallery.wants(&key));
        assert!(!gallery.wants(&key));
        gallery.insert(key.clone(), None);
        assert!(gallery.wants(&key));
    }
}
