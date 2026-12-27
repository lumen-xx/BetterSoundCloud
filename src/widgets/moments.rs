//! Who commented on which moment: small pictures along the waveform.

use iced::advanced::image::Image;
use iced::widget::canvas::{self, Path};
use iced::widget::image::Handle;
use iced::{Element, Event, Point, Rectangle, Renderer, Size, Theme, mouse, touch};

use crate::theme;

const EDGE: f32 = 18.0;
/// From the top of one picture's left edge to the next one's.
const APART: f32 = EDGE + 2.0;

pub struct Moment {
    /// Which comment it is.
    pub index: usize,
    /// How far along the song, from 0 to 1.
    pub along: f32,
    pub face: Option<Handle>,
}

pub struct Moments<'a, M> {
    /// In the order of the song.
    pub all: Vec<Moment>,
    /// The one whose text shows.
    pub shown: Option<usize>,
    pub point: Box<dyn Fn(Option<usize>) -> M + 'a>,
    pub press: Box<dyn Fn(usize) -> M + 'a>,
}

impl<'a, M: Clone + 'a> Moments<'a, M> {
    pub fn view(self) -> Element<'a, M> {
        canvas::Canvas::new(self)
            .width(iced::Fill)
            .height(EDGE)
            .into()
    }

    /// Where the pictures go. One that would cover another is left out; the list has them all.
    fn places(&self, width: f32) -> Vec<(f32, &Moment)> {
        let mut free = f32::NEG_INFINITY;
        let mut places = Vec::new();
        for moment in &self.all {
            let x = (moment.along * width - EDGE / 2.0).clamp(0.0, (width - EDGE).max(0.0));
            if x >= free {
                free = x + APART;
                places.push((x, moment));
            }
        }
        places
    }

    fn under(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        let x = cursor.position_in(bounds)?.x;
        let places = self.places(bounds.width);
        let place = places.iter().find(|(at, _)| (*at..at + EDGE).contains(&x));
        place.map(|(_, moment)| moment.index)
    }
}

impl<M: Clone> canvas::Program<M> for Moments<'_, M> {
    type State = Option<usize>;

    fn update(
        &self,
        state: &mut Option<usize>,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                let under = self.under(bounds, cursor);
                if under == *state {
                    return None;
                }
                *state = under;
                Some(canvas::Action::publish((self.point)(under)))
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                let index = self.under(bounds, cursor)?;
                Some(canvas::Action::publish((self.press)(index)).and_capture())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _: &Option<usize>,
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        for (x, moment) in self.places(bounds.width) {
            let lit = self.shown == Some(moment.index);
            match &moment.face {
                Some(face) => {
                    let place = Rectangle::new(Point::new(x, 0.0), Size::new(EDGE, EDGE));
                    let image = Image {
                        border_radius: (EDGE / 2.0).into(),
                        opacity: if lit { 1.0 } else { 0.72 },
                        ..Image::new(face.clone())
                    };
                    // The corners that get round are those of the clip, not of the picture.
                    frame.with_clip(place, |frame| {
                        frame.draw_image(place, image);
                    });
                }
                None => frame.fill(
                    &Path::circle(Point::new(x + EDGE / 2.0, EDGE / 2.0), EDGE / 2.0),
                    theme::white(if lit { 0.75 } else { 0.4 }),
                ),
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _: &Option<usize>,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match self.under(bounds, cursor) {
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_stay_inside_and_never_cover_each_other() {
        let moments = Moments {
            all: [0.0, 0.01, 0.5, 0.51, 1.0]
                .into_iter()
                .enumerate()
                .map(|(index, along)| Moment {
                    index,
                    along,
                    face: None,
                })
                .collect(),
            shown: None,
            point: Box::new(|_| ()),
            press: Box::new(|_| ()),
        };
        let places = moments.places(400.0);
        let shown: Vec<usize> = places.iter().map(|(_, moment)| moment.index).collect();
        assert_eq!(shown, [0, 2, 4]);
        assert_eq!((places[0].0, places[2].0), (0.0, 400.0 - EDGE));
        assert!(places.windows(2).all(|two| two[1].0 - two[0].0 >= APART));
    }
}
