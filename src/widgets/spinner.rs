//! A small turning arc: something is being worked on.

use iced::widget::canvas::{self, Canvas, Path, Stroke, path::Arc};
use iced::{Element, Radians, Rectangle, Renderer, Theme, mouse};

use crate::theme;

struct Spinner {
    /// Seconds since it began.
    age: f32,
}

pub fn spinner<'a, Message: 'a>(age: f32, size: f32) -> Element<'a, Message> {
    Canvas::new(Spinner { age }).width(size).height(size).into()
}

impl<Message> canvas::Program<Message> for Spinner {
    type State = ();

    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        bounds: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let start = self.age * 6.0;
        let arc = Path::new(|path| {
            path.arc(Arc {
                center: frame.center(),
                radius: bounds.width / 2.0 - 1.0,
                start_angle: Radians(start),
                end_angle: Radians(start + 3.6 + (self.age * 2.5).sin()),
            });
        });
        let stroke = Stroke::default()
            .with_width(1.8)
            .with_color(theme::accent())
            .with_line_cap(canvas::LineCap::Round);
        frame.stroke(&arc, stroke);
        vec![frame.into_geometry()]
    }
}
