//! Widgets iced doesn't have: they animate themselves, so pages stay simple.

pub mod blobs;
pub mod controls;
pub mod motion;
pub mod waveform;

/// Moves `value` towards `target`, the same on slow and fast screens.
pub fn ease(value: &mut f32, target: f32, speed: f32, seconds: f32) -> bool {
    *value += (target - *value) * (1.0 - (-speed * seconds).exp());
    if (target - *value).abs() < 0.002 {
        *value = target;
    }
    *value != target
}
