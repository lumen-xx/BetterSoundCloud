//! A scrollbar that can end above whatever lies over the lower part of a list.

use iced::widget::canvas::{self, Path};
use iced::{Element, Event, Point, Rectangle, Renderer, Size, Theme, mouse, touch};

use crate::theme;

const WIDTH: f32 = 6.0;
/// Around the handle, which makes it easier to grab.
const MARGIN: f32 = 3.0;
const SHORTEST: f32 = 28.0;

/// How far a list is scrolled, how long it is, and how much of it shows.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Reach {
    pub offset: f32,
    pub content: f32,
    pub view: f32,
}

impl Reach {
    fn hidden(self) -> f32 {
        (self.content - self.view).max(0.0)
    }

    /// Where the handle starts on a rail, and how long it is.
    fn handle(self, rail: f32) -> (f32, f32) {
        let length = (rail * self.view / self.content.max(1.0)).clamp(SHORTEST.min(rail), rail);
        let along = (self.offset / self.hidden().max(1.0)).clamp(0.0, 1.0);
        (along * (rail - length), length)
    }

    /// The offset that puts the start of the handle there.
    fn offset_at(self, start: f32, rail: f32) -> f32 {
        let (_, length) = self.handle(rail);
        (start / (rail - length).max(1.0)).clamp(0.0, 1.0) * self.hidden()
    }
}

struct Rail<F> {
    reach: Reach,
    scroll: F,
}

pub fn rail<'a, M: Clone + 'a>(reach: Reach, scroll: impl Fn(f32) -> M + 'a) -> Element<'a, M> {
    canvas::Canvas::new(Rail { reach, scroll })
        .width(WIDTH + 2.0 * MARGIN)
        .height(iced::Fill)
        .into()
}

/// How far below its start the handle is held.
#[derive(Default)]
struct Held(Option<f32>);

impl<M: Clone, F: Fn(f32) -> M> canvas::Program<M> for Rail<F> {
    type State = Held;

    fn update(
        &self,
        state: &mut Held,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        let to = |place: f32, held: f32| {
            let offset = self.reach.offset_at(place - bounds.y - held, bounds.height);
            Some(canvas::Action::publish((self.scroll)(offset)).and_capture())
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if self.reach.hidden() > 0.0 =>
            {
                let place = cursor.position_over(bounds)?.y;
                let (start, length) = self.reach.handle(bounds.height);
                let on = place - bounds.y - start;
                // Beside the handle, its middle comes to the mouse.
                let held = if (0.0..=length).contains(&on) {
                    on
                } else {
                    length / 2.0
                };
                state.0 = Some(held);
                to(place, held)
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => match state.0 {
                Some(held) => to(cursor.land().position()?.y, held),
                None => Some(canvas::Action::request_redraw()),
            },
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                state.0.take().map(|_| canvas::Action::request_redraw())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        state: &Held,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        if self.reach.hidden() <= 0.0 {
            return Vec::new();
        }
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let (start, length) = self.reach.handle(bounds.height);
        let lit = state.0.is_some() || cursor.is_over(bounds);
        frame.fill(
            &Path::rounded_rectangle(
                Point::new(MARGIN, start),
                Size::new(WIDTH, length),
                (WIDTH / 2.0).into(),
            ),
            theme::white(if lit { 0.26 } else { 0.1 }),
        );
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Held,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        let on = self.reach.hidden() > 0.0 && (state.0.is_some() || cursor.is_over(bounds));
        match on {
            // Keeps the list below from taking the click.
            true => mouse::Interaction::Idle,
            false => mouse::Interaction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_handle_reaches_both_ends_and_leads_back_to_the_offset() {
        let at = |offset| Reach {
            offset,
            content: 5700.0,
            view: 700.0,
        };
        let rail = 640.0;
        assert_eq!(at(0.0).handle(rail).0, 0.0);
        let (start, length) = at(5000.0).handle(rail);
        assert!((start + length - rail).abs() < 0.01);
        let (start, _) = at(1234.0).handle(rail);
        assert!((at(0.0).offset_at(start, rail) - 1234.0).abs() < 0.1);
        // Very long lists keep a handle that can be grabbed, and short ones need none.
        let long = Reach {
            content: 1e6,
            ..at(0.0)
        };
        assert_eq!(long.handle(rail).1, SHORTEST);
        let short = Reach {
            content: 300.0,
            ..at(0.0)
        };
        assert_eq!(short.hidden(), 0.0);
    }
}
