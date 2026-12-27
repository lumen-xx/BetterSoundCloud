//! Lets its content be dragged. A press that doesn't move stays a click.

use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::widget::canvas;
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, mouse};

/// The mouse has to move this far first.
const SLACK: f32 = 6.0;

pub struct Drag<'a, Message> {
    content: Element<'a, Message>,
    start: Box<dyn Fn(Point) -> Message + 'a>,
    end: Message,
}

/// `end` may come twice, as [`dragging`] reports it, too.
pub fn draggable<'a, Message>(
    content: impl Into<Element<'a, Message>>,
    start: impl Fn(Point) -> Message + 'a,
    end: Message,
) -> Drag<'a, Message> {
    Drag {
        content: content.into(),
        start: Box::new(start),
        end,
    }
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    /// Pressed, and where the mouse was when it first moved.
    Pressed(Option<Point>),
    Dragged,
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Drag<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let mut cursor = cursor;
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                *state = match cursor.is_over(layout.bounds()) {
                    true => State::Pressed(None),
                    false => State::Idle,
                };
            }
            // In the window, however far the list around is scrolled.
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let State::Pressed(from) = state
                    && from.get_or_insert(*position).distance(*position) > SLACK
                {
                    *state = State::Dragged;
                    shell.publish((self.start)(*position));
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if let State::Dragged = std::mem::take(state) {
                    // The button inside must not take this for a click.
                    cursor = mouse::Cursor::Unavailable;
                    shell.publish(self.end.clone());
                }
            }
            _ => {}
        }
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: Clone + 'a> From<Drag<'a, Message>> for Element<'a, Message> {
    fn from(drag: Drag<'a, Message>) -> Self {
        Self::new(drag)
    }
}

/// Lies over the window during a drag, as the dragged row may scroll away.
struct Dragging<F, M> {
    moved: F,
    end: M,
}

pub fn dragging<'a, M: Clone + 'a>(moved: impl Fn(Point) -> M + 'a, end: M) -> Element<'a, M> {
    canvas::Canvas::new(Dragging { moved, end })
        .width(iced::Fill)
        .height(iced::Fill)
        .into()
}

impl<M: Clone, F: Fn(Point) -> M> canvas::Program<M> for Dragging<F, M> {
    type State = ();

    fn update(
        &self,
        (): &mut (),
        event: &Event,
        _: Rectangle,
        _: mouse::Cursor,
    ) -> Option<canvas::Action<M>> {
        match event {
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                Some(canvas::Action::publish((self.moved)(*position)))
            }
            // Not kept from the row below, which has to let go, too.
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                Some(canvas::Action::publish(self.end.clone()))
            }
            _ => None,
        }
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

    fn mouse_interaction(&self, (): &(), _: Rectangle, _: mouse::Cursor) -> mouse::Interaction {
        mouse::Interaction::Grabbing
    }
}
