//! Sliders and switches like the ones in macOS: a white capsule on a slim track.

use std::time::Instant;

use iced::widget::canvas::{self, Path, Stroke};
use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, mouse, touch, window,
};

use super::ease;
use crate::theme;

const KNOB: Size = Size::new(16.0, 11.0);
const TRACK: f32 = 4.0;

fn capsule(frame: &mut canvas::Frame, center: Point, size: Size, color: Color) {
    frame.fill(
        &Path::rounded_rectangle(
            Point::new(center.x - size.width / 2.0, center.y - size.height / 2.0),
            size,
            (size.height / 2.0).into(),
        ),
        color,
    );
}

fn knob(frame: &mut canvas::Frame, center: Point, size: Size, color: Color) {
    for spread in [5.0, 3.0, 1.5] {
        let shadow = Size::new(size.width + spread, size.height + spread);
        let below = Point::new(center.x, center.y + 1.0);
        capsule(frame, below, shadow, theme::black(0.1));
    }
    capsule(frame, center, size, color);
}

struct Slider<'a, M> {
    from: f64,
    to: f64,
    step: f64,
    value: f64,
    color: Color,
    ticks: bool,
    change: Box<dyn Fn(f64) -> M + 'a>,
    release: Option<M>,
}

struct Sliding {
    shown: Option<f32>,
    pressed: f32,
    dragging: bool,
    at: Instant,
}

impl Default for Sliding {
    fn default() -> Self {
        Self {
            shown: None,
            pressed: 0.0,
            dragging: false,
            at: Instant::now(),
        }
    }
}

/// `ticks` marks every step, for sliders with only a few.
#[allow(
    clippy::too_many_arguments,
    reason = "a slider simply has this many properties"
)]
pub fn slider<'a, M: Clone + 'a>(
    range: std::ops::RangeInclusive<f64>,
    value: f64,
    step: f64,
    ticks: bool,
    color: Color,
    width: impl Into<Length>,
    change: impl Fn(f64) -> M + 'a,
    release: Option<M>,
) -> Element<'a, M> {
    canvas::Canvas::new(Slider {
        from: *range.start(),
        to: *range.end(),
        step,
        value,
        color,
        ticks,
        change: Box::new(change),
        release,
    })
    .width(width)
    .height(24)
    .into()
}

impl<M> Slider<'_, M> {
    fn fraction(&self) -> f32 {
        ((self.value - self.from) / (self.to - self.from)).clamp(0.0, 1.0) as f32
    }

    fn at(&self, x: f32, bounds: Rectangle) -> f64 {
        let reach = (bounds.width - KNOB.width).max(1.0);
        let fraction = ((x - bounds.x - KNOB.width / 2.0) / reach).clamp(0.0, 1.0);
        self.snap(self.from + f64::from(fraction) * (self.to - self.from))
    }

    fn snap(&self, value: f64) -> f64 {
        let steps = ((value - self.from) / self.step).round();
        (self.from + steps * self.step).clamp(self.from, self.to)
    }
}

impl<M: Clone> canvas::Program<M> for Slider<'_, M> {
    type State = Sliding;

    fn update(
        &self,
        state: &mut Sliding,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let target = self.fraction();
        let shown = state.shown.get_or_insert(target);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let elapsed = now
                    .saturating_duration_since(state.at)
                    .as_secs_f32()
                    .min(0.03);
                state.at = *now;
                let speed = if state.dragging { 45.0 } else { 18.0 };
                let moving = ease(shown, target, speed, elapsed);
                let press = f32::from(state.dragging);
                let pressing = ease(&mut state.pressed, press, 18.0, elapsed);
                (moving || pressing).then(canvas::Action::request_redraw)
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                let place = cursor.position_over(bounds)?;
                state.dragging = true;
                let message = (self.change)(self.at(place.x, bounds));
                Some(canvas::Action::publish(message).and_capture())
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. })
                if state.dragging =>
            {
                let value = self.at(cursor.land().position()?.x, bounds);
                match value == self.value {
                    true => Some(canvas::Action::capture()),
                    false => Some(canvas::Action::publish((self.change)(value)).and_capture()),
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. })
                if state.dragging =>
            {
                state.dragging = false;
                Some(match self.release.clone() {
                    Some(message) => canvas::Action::publish(message),
                    None => canvas::Action::request_redraw(),
                })
            }
            _ => {
                let moving = *shown != target;
                moving.then(canvas::Action::request_redraw)
            }
        }
    }

    fn draw(
        &self,
        state: &Sliding,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let middle = bounds.height / 2.0;
        let reach = bounds.width - KNOB.width;
        let place = |fraction: f32| KNOB.width / 2.0 + reach * fraction;
        let x = place(state.shown.unwrap_or_else(|| self.fraction()));
        let rail = |from: f32, to: f32| {
            Path::rounded_rectangle(
                Point::new(from, middle - TRACK / 2.0),
                Size::new((to - from).max(0.0), TRACK),
                (TRACK / 2.0).into(),
            )
        };
        frame.fill(&rail(2.0, bounds.width - 2.0), theme::white(0.15));
        frame.fill(&rail(2.0, x), self.color);
        if self.ticks {
            let count = ((self.to - self.from) / self.step).round() as u32;
            for tick in 0..=count {
                let at = Point::new(place(tick as f32 / count as f32), middle + 9.5);
                frame.fill(&Path::circle(at, 1.0), theme::white(0.28));
            }
        }
        let size = Size::new(
            KNOB.width + state.pressed * 2.0,
            KNOB.height + state.pressed * 2.0,
        );
        knob(&mut frame, Point::new(x, middle), size, Color::WHITE);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Sliding,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match state.dragging || cursor.is_over(bounds) {
            true => mouse::Interaction::Pointer,
            false => mouse::Interaction::None,
        }
    }
}

struct Switch<M> {
    on: bool,
    message: M,
}

pub fn switch<'a, M: Clone + 'a>(on: bool, message: fn(bool) -> M) -> Element<'a, M> {
    canvas::Canvas::new(Switch {
        on,
        message: message(!on),
    })
    .width(42)
    .height(22)
    .into()
}

impl<M: Clone> canvas::Program<M> for Switch<M> {
    type State = Sliding;

    fn update(
        &self,
        state: &mut Sliding,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let target = f32::from(self.on);
        let shown = state.shown.get_or_insert(target);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let elapsed = now
                    .saturating_duration_since(state.at)
                    .as_secs_f32()
                    .min(0.03);
                state.at = *now;
                ease(shown, target, 16.0, elapsed).then(canvas::Action::request_redraw)
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if cursor.is_over(bounds) =>
            {
                Some(canvas::Action::publish(self.message.clone()).and_capture())
            }
            _ => (*shown != target).then(canvas::Action::request_redraw),
        }
    }

    fn draw(
        &self,
        state: &Sliding,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let on = state.shown.unwrap_or(f32::from(self.on));
        let middle = Point::new(bounds.width / 2.0, bounds.height / 2.0);
        let color = theme::blend(theme::white(0.18), theme::accent(), on);
        capsule(&mut frame, middle, bounds.size(), color);
        let size = Size::new(24.0, bounds.height - 4.0);
        let reach = bounds.width - size.width - 4.0;
        let center = Point::new(2.0 + size.width / 2.0 + reach * on, middle.y);
        // White on grey while off, nearly black on white while on.
        let color = theme::blend(Color::WHITE, theme::ON_ACCENT, on);
        knob(&mut frame, center, size, color);
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _: &Sliding,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match cursor.is_over(bounds) {
            true => mouse::Interaction::Pointer,
            false => mouse::Interaction::None,
        }
    }
}

/// Three little bars that dance on the cover of the playing song.
struct Dancing {
    moving: bool,
}

pub fn dancing<'a, M: 'a>(moving: bool, edge: f32) -> Element<'a, M> {
    canvas::Canvas::new(Dancing { moving })
        .width(edge)
        .height(edge)
        .into()
}

impl<M> canvas::Program<M> for Dancing {
    type State = Option<(Instant, Instant)>;

    fn update(
        &self,
        state: &mut Self::State,
        event: &Event,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return None;
        };
        let (_, latest) = state.get_or_insert((*now, *now));
        *latest = *now;
        let next = *now + std::time::Duration::from_millis(40);
        self.moving.then(|| canvas::Action::request_redraw_at(next))
    }

    fn draw(
        &self,
        state: &Self::State,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let time = state.map_or(0.0, |(start, now)| {
            now.saturating_duration_since(start).as_secs_f32()
        });
        let unit = bounds.width / 9.0;
        for (index, speed) in [5.1f32, 6.7, 4.3].into_iter().enumerate() {
            let wave = match self.moving {
                true => ((time * speed + index as f32 * 1.7).sin() * 0.5 + 0.5) * 0.8 + 0.2,
                false => 0.25,
            };
            let height = wave * unit * 4.2;
            let x = unit * (2.75 + index as f32 * 1.75);
            let foot = bounds.height / 2.0 + unit * 2.1;
            frame.stroke(
                &Path::line(Point::new(x, foot), Point::new(x, foot - height)),
                Stroke::default()
                    .with_width(unit)
                    .with_line_cap(canvas::LineCap::Round)
                    .with_color(theme::accent()),
            );
        }
        vec![frame.into_geometry()]
    }
}

/// Lies on a cover and fades in a play button under the mouse.
struct PlayOverlay {
    radius: f32,
}

pub fn play_overlay<'a, M: 'a>(edge: f32, radius: f32) -> Element<'a, M> {
    canvas::Canvas::new(PlayOverlay { radius })
        .width(edge)
        .height(edge)
        .into()
}

impl<M> canvas::Program<M> for PlayOverlay {
    type State = Sliding;

    fn update(
        &self,
        state: &mut Sliding,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let target = f32::from(cursor.is_over(bounds));
        let shown = state.shown.get_or_insert(0.0);
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let elapsed = now
                .saturating_duration_since(state.at)
                .as_secs_f32()
                .min(0.03);
            state.at = *now;
            return ease(shown, target, 18.0, elapsed).then(canvas::Action::request_redraw);
        }
        (*shown != target).then(canvas::Action::request_redraw)
    }

    fn draw(
        &self,
        state: &Sliding,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let shown = state.shown.unwrap_or(0.0);
        if shown == 0.0 {
            return Vec::new();
        }
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.fill(
            &Path::rounded_rectangle(Point::ORIGIN, bounds.size(), self.radius.into()),
            theme::black(0.36 * shown),
        );
        let middle = frame.center();
        let large = bounds.width > 80.0;
        let size = if large { 8.0 } else { 7.0 };
        let color = if large {
            let disc = Path::circle(middle, 22.0);
            frame.fill(&disc, theme::with_alpha(theme::accent(), shown));
            theme::with_alpha(theme::ON_ACCENT, shown)
        } else {
            theme::white(shown)
        };
        // Its weight lies left of its middle, so it sits a little to the right.
        let triangle = Path::new(|path| {
            path.move_to(Point::new(middle.x - size * 0.6, middle.y - size));
            path.line_to(Point::new(middle.x + size * 1.05, middle.y));
            path.line_to(Point::new(middle.x - size * 0.6, middle.y + size));
            path.close();
        });
        frame.fill(&triangle, color);
        frame.stroke(
            &triangle,
            Stroke::default()
                .with_width(2.0)
                .with_line_join(canvas::LineJoin::Round)
                .with_color(color),
        );
        vec![frame.into_geometry()]
    }
}

/// Filled when liked, an outline when not.
struct Heart {
    liked: bool,
    color: Color,
}

pub fn heart_shape<'a, M: 'a>(size: f32, liked: bool, color: Color) -> Element<'a, M> {
    canvas::Canvas::new(Heart { liked, color })
        .width(size)
        .height(size)
        .into()
}

impl<M> canvas::Program<M> for Heart {
    type State = Sliding;

    fn update(
        &self,
        state: &mut Sliding,
        event: &Event,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let target = f32::from(self.liked);
        let shown = state.shown.get_or_insert(target);
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let elapsed = now
                .saturating_duration_since(state.at)
                .as_secs_f32()
                .min(0.03);
            state.at = *now;
            return ease(shown, target, 14.0, elapsed).then(canvas::Action::request_redraw);
        }
        (*shown != target).then(canvas::Action::request_redraw)
    }

    fn draw(
        &self,
        state: &Sliding,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let filled = state.shown.unwrap_or(f32::from(self.liked));
        let at = |x: f32, y: f32| Point::new(x / 24.0 * bounds.width, y / 24.0 * bounds.height);
        let heart = Path::new(|path| {
            path.move_to(at(12.0, 20.5));
            path.bezier_curve_to(at(9.0, 18.0), at(2.0, 13.5), at(2.0, 8.6));
            path.bezier_curve_to(at(2.0, 3.2), at(9.0, 1.4), at(12.0, 6.0));
            path.bezier_curve_to(at(15.0, 1.4), at(22.0, 3.2), at(22.0, 8.6));
            path.bezier_curve_to(at(22.0, 13.5), at(15.0, 18.0), at(12.0, 20.5));
            path.close();
        });
        frame.fill(&heart, theme::with_alpha(self.color, filled));
        frame.stroke(
            &heart,
            Stroke::default()
                .with_width(bounds.width / 12.0)
                .with_line_join(canvas::LineJoin::Round)
                .with_color(theme::blend(theme::FAINT, self.color, filled)),
        );
        vec![frame.into_geometry()]
    }
}

/// Reports where the mouse is pressed and leaves the press to what lies below.
struct Presses<F>(F);

pub fn presses<'a, M: 'a>(message: impl Fn(Point) -> M + 'a) -> Element<'a, M> {
    canvas::Canvas::new(Presses(message))
        .width(iced::Fill)
        .height(iced::Fill)
        .into()
}

impl<M, F: Fn(Point) -> M> canvas::Program<M> for Presses<F> {
    type State = ();

    fn update(
        &self,
        (): &mut (),
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let Event::Mouse(mouse::Event::ButtonPressed(_)) = event else {
            return None;
        };
        let at = cursor.position_in(bounds)?;
        Some(canvas::Action::publish((self.0)(at)))
    }

    fn draw(
        &self,
        (): &(),
        _: &Renderer,
        _: &Theme,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slider_reaches_both_ends_and_snaps_to_its_steps() {
        let slider = Slider {
            from: 0.0,
            to: 10.0,
            step: 1.0,
            value: 0.0,
            color: Color::WHITE,
            ticks: false,
            change: Box::new(|value| value),
            release: None,
        };
        let bounds = Rectangle::new(Point::new(100.0, 0.0), Size::new(224.0, 24.0));
        assert_eq!(slider.at(0.0, bounds), 0.0);
        assert_eq!(slider.at(999.0, bounds), 10.0);
        assert_eq!(slider.at(212.0, bounds), 5.0);
        assert_eq!(slider.at(216.0, bounds), 5.0);
    }
}
