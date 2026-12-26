//! Cover images: download, decode, a blurred version for the background, and its colours.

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
    /// Dark, middle and light, for the moving shapes behind the player.
    pub tones: [Color; 3],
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
            tones: crate::theme::TONES,
        };
    }
    let cover = picture
        .resize_to_fill(edge, edge, FilterType::Triangle)
        .to_rgba8();
    let tiny = image::imageops::resize(&cover, 48, 48, FilterType::Triangle);
    let tones = tones(&tiny);
    let blur = image::imageops::blur(&tiny, 5.0);
    Art {
        cover: handle(cover),
        blur: handle(blur),
        tones,
    }
}

fn handle(picture: RgbaImage) -> Handle {
    let (width, height) = picture.dimensions();
    Handle::from_rgba(width, height, picture.into_raw())
}

fn brightness([r, g, b]: [f32; 3]) -> f32 {
    r * 0.3 + g * 0.59 + b * 0.11
}

/// The cover's shadows, middle and lights, each brought to a brightness that layers well.
fn tones(picture: &RgbaImage) -> [Color; 3] {
    let mut pixels: Vec<[f32; 3]> = picture
        .pixels()
        .map(|pixel| [0, 1, 2].map(|channel| f32::from(pixel[channel]) / 255.0))
        .collect();
    pixels.sort_by(|a, b| brightness(*a).total_cmp(&brightness(*b)));
    let part = (pixels.len() / 3).max(1);
    let mut parts = pixels.chunks(part);
    [0.16, 0.42, 0.74].map(|wanted| {
        let part = parts.next().unwrap_or(&[[0.5; 3]]);
        let mean = [0, 1, 2].map(|channel| {
            part.iter().map(|pixel| pixel[channel]).sum::<f32>() / part.len() as f32 + 0.01
        });
        let gray = brightness(mean);
        let [r, g, b] =
            mean.map(|value| ((gray + (value - gray) * 1.35) / gray * wanted).clamp(0.0, 1.0));
        Color::from_rgb(r, g, b)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tones_go_from_dark_to_light_for_any_cover() {
        for level in [0, 90, 255] {
            let picture = RgbaImage::from_pixel(8, 8, image::Rgba([level, level / 2, 20, 255]));
            let [dark, middle, light] =
                tones(&picture).map(|color| brightness([color.r, color.g, color.b]));
            assert!(dark < middle && middle < light, "{dark} {middle} {light}");
        }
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
