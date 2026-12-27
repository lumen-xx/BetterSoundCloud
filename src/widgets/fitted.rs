//! One line of text for a narrow place: it ends in "…", or runs through in a loop.

use std::time::{Duration, Instant};

use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, renderer};
use iced::{Color, Element, Event, Fill, Font, Length, Point, Rectangle, Shrink, Size, Theme};
use iced::{mouse, window};

/// Rests at the start of every round.
const HOLD: f32 = 2.0;
/// Points a second.
const SPEED: f32 = 30.0;
/// Between the end and the next beginning.
const GAP: f32 = 40.0;

type Paragraph = <iced::Renderer as text::Renderer>::Paragraph;

pub struct Fitted {
    content: String,
    size: f32,
    color: Color,
    font: Font,
    runs: bool,
    /// Only as wide as its text.
    hugs: bool,
}

impl Fitted {
    pub fn hugging(self) -> Self {
        Self { hugs: true, ..self }
    }
}

/// Cut with "…" when it is too long.
pub fn shortened(content: String, size: f32, color: Color, font: Font) -> Fitted {
    Fitted {
        content,
        size,
        color,
        font,
        runs: false,
        hugs: false,
    }
}

/// Runs through in a loop when it is too long.
pub fn running(content: String, size: f32, color: Color, font: Font) -> Fitted {
    Fitted {
        runs: true,
        ..shortened(content, size, color, font)
    }
}

struct State {
    content: String,
    size: f32,
    width: f32,
    paragraph: Paragraph,
    /// The whole text's width, if that is more than there is room for.
    over: Option<f32>,
    since: Instant,
}

fn paragraph(content: &str, size: f32, font: Font) -> Paragraph {
    Paragraph::with_text(text::Text {
        content,
        bounds: Size::INFINITE,
        size: size.into(),
        line_height: text::LineHeight::default(),
        font,
        align_x: text::Alignment::Default,
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    })
}

/// As much of the text as fits, with "…" behind it.
fn cut(content: &str, width: f32, measure: impl Fn(&str) -> f32) -> String {
    let ends: Vec<usize> = content.char_indices().map(|(at, _)| at).collect();
    let with = |count: usize| format!("{}…", content[..ends[count]].trim_end());
    let (mut fits, mut over) = (0, ends.len());
    while fits + 1 < over {
        let middle = usize::midpoint(fits, over);
        if measure(&with(middle)) <= width {
            fits = middle;
        } else {
            over = middle;
        }
    }
    if ends.is_empty() {
        String::new()
    } else {
        with(fits)
    }
}

/// How far the text has moved, and how long it still rests.
fn place(elapsed: f32, whole: f32) -> (f32, f32) {
    let round = HOLD + (whole + GAP) / SPEED;
    let at = elapsed % round;
    (((at - HOLD) * SPEED).max(0.0), (HOLD - at).max(0.0))
}

impl<Message> Widget<Message, Theme, iced::Renderer> for Fitted {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            content: String::new(),
            size: 0.0,
            width: -1.0,
            paragraph: Paragraph::default(),
            over: None,
            since: Instant::now(),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(if self.hugs { Shrink } else { Fill }, Shrink)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        _: &iced::Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let state = tree.state.downcast_mut::<State>();
        let width = limits.max().width;
        let same = state.content == self.content && state.size == self.size;
        if !same || state.width != width {
            let whole = paragraph(&self.content, self.size, self.font);
            let wide = whole.min_width();
            state.over = (wide > width + 0.5).then_some(wide);
            state.paragraph = if state.over.is_some() && !self.runs {
                let short = cut(&self.content, width, |text| {
                    paragraph(text, self.size, self.font).min_width()
                });
                paragraph(&short, self.size, self.font)
            } else {
                whole
            };
            if !same {
                state.since = Instant::now();
            }
            state.content.clone_from(&self.content);
            state.size = self.size;
            state.width = width;
        }
        let width = match self.hugs {
            true => state.paragraph.min_width().min(width),
            false => width,
        };
        layout::Node::new(Size::new(width, state.paragraph.min_height()))
    }

    fn operate(
        &mut self,
        _: &mut Tree,
        layout: Layout<'_>,
        _: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.text(None, layout.bounds(), &self.content);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &iced::Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let (Event::Window(window::Event::RedrawRequested(now)), true, Some(whole)) =
            (event, self.runs, state.over)
        else {
            return;
        };
        let elapsed = now.saturating_duration_since(state.since).as_secs_f32();
        match place(elapsed, whole) {
            (_, rest) if rest > 0.0 => {
                shell.request_redraw_at(*now + Duration::from_secs_f32(rest));
            }
            _ => shell.request_redraw(),
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        _: &Theme,
        _: &renderer::Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let Some(clip) = bounds.intersection(viewport) else {
            return;
        };
        let mut write = |x: f32| {
            let at = Point::new(bounds.x + x, bounds.y);
            renderer.fill_paragraph(&state.paragraph, at, self.color, clip);
        };
        match state.over.filter(|_| self.runs) {
            Some(whole) => {
                let (moved, _) = place(state.since.elapsed().as_secs_f32(), whole);
                write(-moved);
                write(whole + GAP - moved);
            }
            None => write(0.0),
        }
    }
}

impl<'a, Message: 'a> From<Fitted> for Element<'a, Message> {
    fn from(fitted: Fitted) -> Self {
        Self::new(fitted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_names_end_in_dots() {
        let wide = |text: &str| text.chars().count() as f32;
        assert_eq!(cut("Juice WRLD", 7.0, wide), "Juice…");
        assert_eq!(cut("Ünïcödé name", 5.0, wide), "Ünïc…");
        assert_eq!(cut("abc", 0.0, wide), "…");
        assert_eq!(cut("", 5.0, wide), "");
    }

    #[test]
    fn a_running_title_rests_and_starts_over_seamlessly() {
        assert_eq!(place(1.0, 200.0), (0.0, 1.0));
        assert!((place(3.0, 200.0).0 - SPEED).abs() < 0.01);
        let round = HOLD + (200.0 + GAP) / SPEED;
        assert!((place(round - 0.01, 200.0).0 - (200.0 + GAP)).abs() < 1.0);
        assert!(place(round + 0.01, 200.0).0 == 0.0);
    }
}
