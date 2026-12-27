//! Draws its content somewhere else, or only a part of it, without changing the layout: for things
//! that glide in.

use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use iced::{Element, Event, Length, Rectangle, Size, Vector, mouse};

pub struct Motion<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
    offset: Vector,
    hidden: f32,
}

pub fn motion<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Motion<'a, Message, Theme, Renderer> {
    Motion {
        content: content.into(),
        offset: Vector::ZERO,
        hidden: 0.0,
    }
}

impl<Message, Theme, Renderer> Motion<'_, Message, Theme, Renderer> {
    pub fn offset(mut self, offset: Vector) -> Self {
        self.offset = offset;
        self
    }

    /// Leaves out this much on the left; the rest, and its corners, stay where they are.
    pub fn hidden(mut self, width: f32) -> Self {
        self.hidden = width;
        self
    }
}

impl<Message, Theme, Renderer: renderer::Renderer> Widget<Message, Theme, Renderer>
    for Motion<'_, Message, Theme, Renderer>
{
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
        if self.hidden > 0.0 {
            let bounds = layout.bounds();
            let shown = Rectangle {
                x: bounds.x + self.hidden,
                width: (bounds.width - self.hidden).max(0.0),
                ..bounds
            };
            if let Some(shown) = shown.intersection(viewport) {
                renderer.with_layer(shown, |renderer| {
                    let content = self.content.as_widget();
                    let tree = &tree.children[0];
                    content.draw(tree, renderer, theme, style, layout, cursor, &shown);
                });
            }
            return;
        }
        let moved = self.offset;
        let content = self.content.as_widget();
        let tree = &tree.children[0];
        if moved == Vector::ZERO {
            content.draw(tree, renderer, theme, style, layout, cursor, viewport);
        } else {
            renderer.with_translation(moved, |renderer| {
                let viewport = *viewport - moved;
                content.draw(tree, renderer, theme, style, layout, cursor, &viewport);
            });
        }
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

impl<'a, Message: 'a, Theme: 'a, Renderer: renderer::Renderer + 'a>
    From<Motion<'a, Message, Theme, Renderer>> for Element<'a, Message, Theme, Renderer>
{
    fn from(motion: Motion<'a, Message, Theme, Renderer>) -> Self {
        Self::new(motion)
    }
}
