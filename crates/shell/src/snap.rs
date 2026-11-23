//! A wrapper that makes what it holds a whole number of pixels wide.
//!
//! Parallelogram islands are three pieces side by side: two slanted end
//! pictures and the middle. When the middle's width had a fraction (text is
//! rarely a whole number of pixels), the pieces after it sat between pixels,
//! leaving a faint seam (found in VM testing). Rounding the middle's width
//! up keeps every piece on whole pixels.

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{tree, Operation, Tree};
use iced::advanced::{overlay, renderer, Clipboard, Shell, Widget};
use iced::{mouse, Element, Event, Length, Rectangle, Size, Vector};

pub struct Snap<'a, Message, Theme, Renderer> {
    content: Element<'a, Message, Theme, Renderer>,
}

/// Wraps `content` so its width is rounded up to whole pixels.
pub fn snap<'a, Message, Theme, Renderer>(
    content: impl Into<Element<'a, Message, Theme, Renderer>>,
) -> Snap<'a, Message, Theme, Renderer> {
    Snap {
        content: content.into(),
    }
}

/// Rounds a width up to a whole number of pixels.
pub fn whole(width: f32) -> f32 {
    // A hair of slack so 30.0000001 stays 30.
    (width - 0.001).ceil().max(0.0)
}

impl<Message, Theme, Renderer: iced::advanced::Renderer> Widget<Message, Theme, Renderer>
    for Snap<'_, Message, Theme, Renderer>
{
    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits);
        let width = whole(child.size().width);
        // Lay it out again at exactly that width, so its background fills
        // all of it.
        let (min, max) = (limits.min(), limits.max());
        let exact = layout::Limits::new(
            Size::new(width, min.height),
            Size::new(width.max(min.width), max.height),
        );
        let child = self
            .content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, &exact);
        let size = child.size();
        layout::Node::with_children(Size::new(width, size.height), vec![child])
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
        if let Some(child) = layout.children().next() {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                child,
                cursor,
                viewport,
            );
        }
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(child) = layout.children().next() {
            self.content
                .as_widget_mut()
                .operate(&mut tree.children[0], child, renderer, operation);
        }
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
        if let Some(child) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                child,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        layout
            .children()
            .next()
            .map(|child| {
                self.content.as_widget().mouse_interaction(
                    &tree.children[0],
                    child,
                    cursor,
                    viewport,
                    renderer,
                )
            })
            .unwrap_or_default()
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child = layout.children().next()?;
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            child,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a, Theme: 'a, Renderer: iced::advanced::Renderer + 'a>
    From<Snap<'a, Message, Theme, Renderer>> for Element<'a, Message, Theme, Renderer>
{
    fn from(snap: Snap<'a, Message, Theme, Renderer>) -> Self {
        Element::new(snap)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn widths_round_up_to_whole_pixels() {
        assert_eq!(super::whole(30.0), 30.0);
        assert_eq!(super::whole(30.0000001), 30.0);
        assert_eq!(super::whole(30.2), 31.0);
        assert_eq!(super::whole(30.9), 31.0);
    }
}
