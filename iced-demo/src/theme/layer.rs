//! Keeps the underlying scroll positions while a modal owns all input.
use super::ArcanixTheme;
use iced::{
    Element, Event, Length, Rectangle, Renderer, Size,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, renderer,
        widget::{Operation, Tree},
    },
};
struct Layer<'a, M> {
    inner: Element<'a, M, ArcanixTheme>,
    theme: ArcanixTheme,
    inert: bool,
}
pub fn layer<'a, M: 'a>(
    inner: Element<'a, M, ArcanixTheme>,
    theme: &ArcanixTheme,
    inert: bool,
) -> Element<'a, M, ArcanixTheme> {
    Element::new(Layer {
        inner,
        theme: theme.clone(),
        inert,
    })
}
impl<M> Widget<M, ArcanixTheme, Renderer> for Layer<'_, M> {
    fn size(&self) -> Size<Length> {
        self.inner.as_widget().size()
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.inner)]
    }
    fn diff(&self, t: &mut Tree) {
        t.diff_children(std::slice::from_ref(&self.inner))
    }
    fn layout(&mut self, t: &mut Tree, r: &Renderer, l: &layout::Limits) -> layout::Node {
        self.inner.as_widget_mut().layout(&mut t.children[0], r, l)
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, r: &Renderer, op: &mut dyn Operation) {
        if !self.inert {
            self.inner
                .as_widget_mut()
                .operate(&mut t.children[0], l, r, op)
        }
    }
    fn update(
        &mut self,
        t: &mut Tree,
        e: &Event,
        l: Layout<'_>,
        c: mouse::Cursor,
        r: &Renderer,
        b: &mut dyn Clipboard,
        s: &mut Shell<'_, M>,
        v: &Rectangle,
    ) {
        if !self.inert {
            self.inner
                .as_widget_mut()
                .update(&mut t.children[0], e, l, c, r, b, s, v)
        }
    }
    fn mouse_interaction(
        &self,
        t: &Tree,
        l: Layout<'_>,
        c: mouse::Cursor,
        v: &Rectangle,
        r: &Renderer,
    ) -> mouse::Interaction {
        if self.inert {
            Default::default()
        } else {
            self.inner
                .as_widget()
                .mouse_interaction(&t.children[0], l, c, v, r)
        }
    }
    fn draw(
        &self,
        t: &Tree,
        r: &mut Renderer,
        _: &ArcanixTheme,
        style: &renderer::Style,
        l: Layout<'_>,
        c: mouse::Cursor,
        v: &Rectangle,
    ) {
        self.inner.as_widget().draw(
            &t.children[0],
            r,
            &self.theme,
            style,
            l,
            if self.inert {
                mouse::Cursor::Unavailable
            } else {
                c
            },
            v,
        )
    }
}
