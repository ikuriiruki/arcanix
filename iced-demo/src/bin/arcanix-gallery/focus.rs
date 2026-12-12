use iced::{
    Rectangle, Vector,
    advanced::widget::{
        Id, Operation,
        operation::{Focusable, Outcome, Scrollable},
    },
};
#[derive(Clone, Debug)]
pub struct Target {
    pub id: Id,
    pub scroll: Option<(Id, f32)>,
}
#[derive(Default)]
pub struct Scan {
    current: Option<usize>,
    items: Vec<Target>,
    viewport: Option<(Id, Rectangle, f32)>,
    reverse: bool,
}
impl Scan {
    pub fn new(reverse: bool) -> Self {
        Self {
            reverse,
            ..Default::default()
        }
    }
}
fn delta(view: Rectangle, mut item: Rectangle, offset: f32) -> f32 {
    item.y -= offset;
    if item.y < view.y {
        item.y - view.y
    } else {
        (item.y + item.height - view.y - view.height).max(0.)
    }
}
impl Operation<Target> for Scan {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation<Target>)) {
        let prev = self.viewport.clone();
        visit(self);
        self.viewport = prev;
    }
    fn scrollable(
        &mut self,
        id: Option<&Id>,
        b: Rectangle,
        _: Rectangle,
        v: Vector,
        _: &mut dyn Scrollable,
    ) {
        self.viewport = id.cloned().map(|id| (id, b, v.y))
    }
    fn focusable(&mut self, id: Option<&Id>, b: Rectangle, state: &mut dyn Focusable) {
        let Some(id) = id else { return };
        if state.is_focused() {
            self.current = Some(self.items.len())
        }
        let scroll = self
            .viewport
            .as_ref()
            .map(|(id, view, y)| (id.clone(), delta(*view, b.expand(5.), *y)))
            .filter(|(_, d)| d.abs() > 0.5);
        self.items.push(Target {
            id: id.clone(),
            scroll,
        })
    }
    fn finish(&self) -> Outcome<Target> {
        let n = self.items.len();
        if n == 0 {
            return Outcome::None;
        }
        let i = match (self.current, self.reverse) {
            (Some(i), true) => (i + n - 1) % n,
            (Some(i), false) => (i + 1) % n,
            (None, true) => n - 1,
            _ => 0,
        };
        Outcome::Some(self.items[i].clone())
    }
}
impl Target {
    pub fn task<M: 'static>(self) -> iced::Task<M> {
        use iced::widget::{operation, scrollable::AbsoluteOffset};
        let focus = operation::focus(self.id);
        if let Some((id, y)) = self.scroll {
            operation::scroll_by(id, AbsoluteOffset { x: 0., y }).chain(focus)
        } else {
            focus
        }
    }
}
#[test]
fn reveal_both_directions() {
    let view = Rectangle {
        x: 0.,
        y: 100.,
        width: 100.,
        height: 100.,
    };
    let item = Rectangle {
        y: 220.,
        height: 20.,
        ..view
    };
    assert_eq!(delta(view, item, 0.), 40.);
    assert_eq!(delta(view, item, 40.), 0.);
    assert_eq!(delta(view, item, 140.), -20.);
}

#[cfg(all(test, feature = "software", not(feature = "gpu")))]
mod integration {
    use super::*;
    use crate::{Gallery, Msg};
    use iced::{
        Size,
        advanced::{
            Layout, layout,
            widget::{Tree, operation},
        },
    };
    fn route(g: &Gallery, start: &'static str, reverse: bool) -> Vec<Id> {
        let mut el = g.view();
        let mut tree = Tree::new(&el);
        let widget = el.as_widget_mut();
        let renderer = iced::Renderer::new(g.theme.font("body"), 14.into());
        let node = widget.layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(1100., 700.)),
        );
        let layout = Layout::new(&node);
        widget.operate(
            &mut tree,
            layout,
            &renderer,
            &mut operation::focusable::focus(Id::new(start)),
        );
        let mut scan = Scan::new(reverse);
        widget.operate(
            &mut tree,
            layout,
            &renderer,
            &mut operation::black_box(&mut scan),
        );
        assert!(scan.current.is_some(), "missing {start}");
        let mut ids = scan.items.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
        let mut unique = std::collections::HashSet::new();
        assert!(ids.iter().all(|i| unique.insert(i)), "duplicate focus ids");
        if let Outcome::Some(next) = scan.finish() {
            ids.push(next.id)
        } else {
            panic!("no traversal")
        }
        ids
    }
    #[test]
    fn modal_scope() {
        let mut g = Gallery::default();
        let _ = g.update(Msg::Dialog);
        assert_eq!(
            route(&g, "cancel", false),
            ["agree", "cancel", "agree"].map(Id::new)
        );
        let _ = g.update(Msg::Agree);
        assert_eq!(
            route(&g, "confirm", false),
            ["agree", "cancel", "confirm", "agree"].map(Id::new)
        );
        assert_eq!(route(&g, "agree", true).last(), Some(&Id::new("confirm")));
    }
    #[test]
    fn unique_panels_and_menu() {
        let mut g = Gallery::default();
        let _ = g.update(Msg::Nav(3));
        assert!(route(&g, "hex0", false).contains(&Id::new("hex1")));
        let _ = g.update(Msg::Nav(2));
        assert_eq!(route(&g, "wheel", false).last(), Some(&Id::new("open")));
        let _ = g.update(Msg::Menu(crate::menu::Action::Open(false)));
        assert!(!route(&g, "open", false).contains(&Id::new("wheel")));
        let _ = g.update(Msg::Nav(1));
        let ids = route(&g, "check", false);
        assert_eq!(ids.last(), Some(&Id::new("sample-input")));
        for id in ["choose", "toggle", "check", "level"] {
            assert!(ids.contains(&Id::new(id)));
        }
    }
}
