//! The song as SoundCloud shows it: drag anywhere on it to move there.

use std::sync::Arc;
use std::time::Instant;

use iced::widget::canvas::{self, Path, Text};
use iced::{
    Color, Element, Event, Font, Pixels, Point, Rectangle, Renderer, Size, Theme, alignment, mouse,
    touch, window,
};

use super::ease;
use crate::theme;

/// Loudness from 0 to 1 along the whole song.
pub type Peaks = Arc<[f32]>;

pub struct Waveform<'a, M> {
    pub peaks: Option<Peaks>,
    pub position: f64,
    pub duration: f64,
    pub color: Color,
    /// Shows a mirrored lower half and the time under the mouse.
    pub detailed: bool,
    pub drag: Box<dyn Fn(f64) -> M + 'a>,
    pub release: M,
    /// Hears where the mouse is, to show the time there. Without it, the time is on the wave.
    pub peek: Option<Box<dyn Fn(Option<Peek>) -> M + 'a>>,
}

/// A moment under the mouse, and where the wave is in the window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Peek {
    pub at: f64,
    pub wave: Rectangle,
}

pub struct State {
    /// The shape on show, and the one it comes from: a new song reshapes the bars in place.
    shown: Option<Peaks>,
    before: Option<Peaks>,
    grown: f32,
    /// Seconds without a shape for the song, and how far the bars have settled into a ripple.
    waited: f32,
    ripple: f32,
    hover: f32,
    dragging: bool,
    peeking: bool,
    at: Instant,
    time: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            shown: None,
            before: None,
            grown: 0.0,
            waited: 0.0,
            ripple: 0.0,
            hover: 0.0,
            dragging: false,
            peeking: false,
            at: Instant::now(),
            time: 0.0,
        }
    }
}

impl<'a, M: Clone + 'a> Waveform<'a, M> {
    pub fn view(self, height: f32) -> Element<'a, M> {
        canvas::Canvas::new(self)
            .width(iced::Fill)
            .height(height)
            .into()
    }

    fn seconds(&self, x: f32, bounds: Rectangle) -> f64 {
        f64::from(((x - bounds.x) / bounds.width.max(1.0)).clamp(0.0, 1.0)) * self.duration
    }
}

impl State {
    /// Takes over the shape of another song. Until it is known, the old one stays.
    fn follow(&mut self, peaks: Option<&Peaks>) {
        let Some(peaks) = peaks else { return };
        if !self
            .shown
            .as_ref()
            .is_some_and(|shown| Arc::ptr_eq(shown, peaks))
        {
            self.before = self.shown.replace(peaks.clone());
            self.grown = 0.0;
        }
    }

    /// How tall a bar is, from 0 to 1.
    fn level(&self, index: usize, count: usize) -> f32 {
        let of = |peaks: &Option<Peaks>| {
            let peaks = peaks.as_ref().filter(|peaks| !peaks.is_empty());
            peaks.map_or(0.0, |peaks| bar(peaks, index, count).powf(1.5))
        };
        let before = of(&self.before);
        let shape = before + (of(&self.shown) - before) * self.grown;
        let along = index as f32 / count as f32;
        let ripple = 0.10 + 0.07 * (self.time * 4.0 - along * 9.0).sin();
        shape + (ripple - shape) * self.ripple
    }
}

/// The loudest peak among those that fall on one bar, so nothing short gets lost.
fn bar(peaks: &[f32], index: usize, count: usize) -> f32 {
    let from = index * peaks.len() / count;
    let to = ((index + 1) * peaks.len() / count).max(from + 1);
    peaks[from.min(peaks.len())..to.min(peaks.len())]
        .iter()
        .copied()
        .fold(0.0, f32::max)
}

impl<M: Clone> canvas::Program<M> for Waveform<'_, M> {
    type State = State;

    fn update(
        &self,
        state: &mut State,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let usable = self.duration > 0.0;
        state.follow(self.peaks.as_ref());
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let elapsed = now
                    .saturating_duration_since(state.at)
                    .as_secs_f32()
                    .min(0.03);
                state.at = *now;
                state.time += elapsed;
                let over = f32::from(usable && (state.dragging || cursor.is_over(bounds)));
                let hovering = ease(&mut state.hover, over, 14.0, elapsed);
                let waiting = usable && self.peaks.is_none();
                let growing = ease(&mut state.grown, 1.0, 11.0, elapsed);
                // Short waits don't show at all.
                state.waited = if waiting { state.waited + elapsed } else { 0.0 };
                let still = state.shown.is_none() || state.waited > 0.7;
                let ripple = f32::from(waiting && still);
                let settling = ease(&mut state.ripple, ripple, 9.0, elapsed);
                (hovering || growing || waiting || settling).then(canvas::Action::request_redraw)
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if usable =>
            {
                let place = cursor.position_over(bounds)?;
                state.dragging = true;
                let message = (self.drag)(self.seconds(place.x, bounds));
                Some(canvas::Action::publish(message).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => {
                if state.dragging {
                    let place = cursor.land().position()?;
                    let message = (self.drag)(self.seconds(place.x, bounds));
                    return Some(canvas::Action::publish(message).and_capture());
                }
                let over = cursor.position_over(bounds).filter(|_| usable);
                if let Some(peek) = &self.peek
                    && (over.is_some() || state.peeking)
                {
                    state.peeking = over.is_some();
                    let place = over.map(|place| Peek {
                        at: self.seconds(place.x, bounds),
                        wave: bounds,
                    });
                    return Some(canvas::Action::publish(peek(place)));
                }
                (over.is_some() || state.hover > 0.0).then(canvas::Action::request_redraw)
            }
            Event::Mouse(mouse::Event::CursorLeft) if state.peeking && !state.dragging => {
                state.peeking = false;
                let peek = self.peek.as_ref()?;
                Some(canvas::Action::publish(peek(None)))
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. })
                if state.dragging =>
            {
                state.dragging = false;
                Some(canvas::Action::publish(self.release.clone()))
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &State,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let (width, pitch) = if self.detailed {
            (2.0, 3.0)
        } else {
            (2.0, 3.5)
        };
        let count = ((bounds.width / pitch) as usize).max(1);
        // In detail, the upper part takes two thirds and its reflection the rest.
        let upper = if self.detailed { 0.64 } else { 0.5 } * bounds.height;
        let lower = bounds.height - upper;
        let played = (self.position / self.duration.max(0.001)).clamp(0.0, 1.0) as f32;
        let head = played * bounds.width;
        let pointer = cursor
            .position_in(bounds)
            .filter(|_| self.duration > 0.0)
            .map(|place| place.x);
        for index in 0..count {
            let x = index as f32 * pitch;
            let middle = (x + width / 2.0) / bounds.width;
            let level = if self.duration > 0.0 {
                state.level(index, count)
            } else {
                0.0
            };
            let between = pointer.is_some_and(|pointer| {
                let center = middle * bounds.width;
                (center > head) != (center > pointer)
            });
            let color = match middle < played {
                true if between => theme::with_alpha(self.color, 0.62),
                true => self.color,
                false if between => theme::white(0.62),
                false if self.detailed => theme::white(0.36),
                false => theme::white(0.27 + 0.05 * state.hover),
            };
            let tall = (level * (upper - 1.0)).max(1.0);
            frame.fill_rectangle(Point::new(x, upper - tall), Size::new(width, tall), color);
            let reflected = if self.detailed {
                Color {
                    a: color.a * 0.4,
                    ..color
                }
            } else {
                color
            };
            let deep = (level * (lower - 1.0)).max(1.0);
            let gap = if self.detailed { 1.0 } else { 0.0 };
            frame.fill_rectangle(
                Point::new(x, upper + gap),
                Size::new(width, deep - gap),
                reflected,
            );
        }
        if self.duration > 0.0 {
            let thick = 1.0 + state.hover;
            frame.fill_rectangle(
                Point::new((head - thick / 2.0).clamp(0.0, bounds.width - thick), 0.0),
                Size::new(thick, bounds.height),
                theme::white(0.55 + 0.45 * state.hover),
            );
        }
        if let Some(x) = pointer.filter(|_| self.peek.is_none() && state.hover > 0.05) {
            let time = crate::views::time(self.seconds(x + bounds.x, bounds));
            let size = Size::new(time.len() as f32 * 6.2 + 10.0, 17.0);
            let left = (x - size.width / 2.0).clamp(0.0, (bounds.width - size.width).max(0.0));
            let corner = Point::new(left, (bounds.height - size.height) / 2.0);
            frame.fill(
                &Path::rounded_rectangle(corner, size, 5.0.into()),
                theme::black(0.82 * state.hover),
            );
            frame.fill_text(Text {
                content: time,
                position: Point::new(left + size.width / 2.0, bounds.height / 2.0),
                color: theme::white(state.hover),
                size: Pixels(11.0),
                font: Font { ..theme::MEDIUM },
                align_x: alignment::Horizontal::Center.into(),
                align_y: alignment::Vertical::Center,
                ..Text::default()
            });
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &State,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match self.duration > 0.0 && (state.dragging || cursor.is_over(bounds)) {
            true => mouse::Interaction::Pointer,
            false => mouse::Interaction::None,
        }
    }
}

/// SoundCloud has the shape of most songs ready: some 1800 heights as JSON next to a picture.
pub async fn ready_made(http: reqwest::Client, url: String) -> Option<Peaks> {
    let answer = http.get(address(&url)?).send().await.ok()?;
    let body = answer.error_for_status().ok()?.bytes().await.ok()?;
    heights(&body)
}

/// Only SoundCloud's own servers are asked.
fn address(url: &str) -> Option<reqwest::Url> {
    let mut url = reqwest::Url::parse(url).ok()?;
    let host = url.host_str()?;
    if url.scheme() != "https" || !(host == "sndcdn.com" || host.ends_with(".sndcdn.com")) {
        return None;
    }
    if let Some(name) = url.path().strip_suffix(".png") {
        let path = format!("{name}.json");
        url.set_path(&path);
    }
    Some(url)
}

fn heights(body: &[u8]) -> Option<Peaks> {
    #[derive(serde::Deserialize)]
    struct Ready {
        samples: Vec<f32>,
    }
    let samples = serde_json::from_slice::<Ready>(body).ok()?.samples;
    let highest = samples.iter().copied().fold(0.0, f32::max);
    (highest > 0.0).then(|| {
        let share = |height: &f32| (height / highest).clamp(0.0, 1.0);
        samples.iter().map(share).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bars_keep_the_loudest_moment_and_cover_the_whole_song() {
        let mut peaks = vec![0.1; 1000];
        peaks[999] = 1.0;
        peaks[500] = 0.9;
        assert_eq!(bar(&peaks, 9, 10), 1.0);
        assert_eq!(bar(&peaks, 5, 10), 0.9);
        assert_eq!(bar(&peaks, 0, 10), 0.1);
        assert_eq!(bar(&[0.5], 7, 10), 0.5);
        assert_eq!(bar(&[], 0, 10), 0.0);
    }
    #[test]
    fn another_song_reshapes_the_bars_without_dropping_them() {
        let (loud, quiet): (Peaks, Peaks) = (vec![1.0; 50].into(), vec![0.25; 50].into());
        let mut state = State::default();
        state.follow(Some(&loud));
        state.grown = 1.0;
        // Still loading, then there: at first nothing moves.
        state.follow(None);
        assert_eq!(state.level(10, 50), 1.0);
        state.follow(Some(&quiet));
        assert_eq!(state.level(10, 50), 1.0);
        // The same song again doesn't start over.
        state.grown = 0.5;
        state.follow(Some(&quiet));
        assert!((state.level(10, 50) - 0.5625).abs() < 0.001);
        state.grown = 1.0;
        assert_eq!(state.level(10, 50), 0.125);
    }

    #[test]
    fn ready_made_shapes_come_only_from_soundcloud() {
        let of = |url| address(url).map(String::from);
        assert_eq!(
            of("https://wave.sndcdn.com/abc_m.png").as_deref(),
            Some("https://wave.sndcdn.com/abc_m.json")
        );
        assert_eq!(of("https://example.com/abc_m.png"), None);
        assert_eq!(of("https://evilsndcdn.com/abc_m.png"), None);
        assert_eq!(of("http://wave.sndcdn.com/abc_m.png"), None);
        let ready = heights(br#"{"width":4,"height":140,"samples":[0,35,70,14]}"#).unwrap();
        assert_eq!(*ready, [0.0, 0.5, 1.0, 0.2]);
        assert!(heights(br#"{"samples":[]}"#).is_none() && heights(b"no").is_none());
    }
}
