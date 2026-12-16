//! Exercise the real iced reconciliation and input path, without a window.
#[test]
fn keyed_input_reorder() {
    use super::{ArcanixTheme, tests::test_renderer};
    use iced::{
        Element, Event, Rectangle, Size,
        advanced::{
            Layout, Shell, clipboard, layout, mouse,
            widget::{Id, Operation, Tree, operation},
        },
        keyboard::{self, Key, Location, key},
        widget::{keyed, text_input},
    };

    struct Focus(Vec<Id>);
    impl Operation for Focus {
        fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
            visit(self);
        }
        fn focusable(
            &mut self,
            id: Option<&Id>,
            _: Rectangle,
            state: &mut dyn operation::Focusable,
        ) {
            if state.is_focused() {
                self.0.push(id.unwrap().clone());
            }
        }
    }

    let ids = [Id::new("A"), Id::new("B")];
    let mut values = [String::from("aa"), String::from("bb")];
    let renderer = test_renderer(&ArcanixTheme::default());
    let bounds = Rectangle::with_size(Size::new(380., 240.));
    let limits = layout::Limits::new(Size::ZERO, bounds.size());
    let view = |keys: [usize; 2]| -> Element<'_, (usize, String), ArcanixTheme> {
        keys.into_iter()
            .fold(keyed::Column::new(), |column, k| {
                column.push(
                    k,
                    text_input("", &values[k])
                        .id(ids[k].clone())
                        .on_input(move |s| (k, s)),
                )
            })
            .into()
    };

    let selected = 1;
    let before = [0, 1];
    let after = [1, 0];
    let selected_flags = |keys: [usize; 2]| keys.map(|key| key == selected);
    assert_eq!(selected_flags(before), [false, true]);
    let mut original = view(before);
    let mut tree = Tree::new(&original);
    let node = original
        .as_widget_mut()
        .layout(&mut tree, &renderer, &limits);
    let layout = Layout::new(&node);
    original.as_widget_mut().operate(
        &mut tree,
        layout,
        &renderer,
        &mut operation::focusable::focus(ids[selected].clone()),
    );
    let mut focus = Focus(Vec::new());
    original
        .as_widget_mut()
        .operate(&mut tree, layout, &renderer, &mut focus);
    assert_eq!(focus.0, [ids[1].clone()]);
    drop(original);

    let mut reordered = view(after);
    tree.diff(&reordered);
    let widget = reordered.as_widget_mut();
    let node = widget.layout(&mut tree, &renderer, &limits);
    let mut messages = vec![];
    widget.update(
        &mut tree,
        &Event::Keyboard(keyboard::Event::KeyPressed {
            key: Key::Character("x".into()),
            modified_key: Key::Character("x".into()),
            physical_key: key::Physical::Code(key::Code::KeyX),
            location: Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: Some("x".into()),
            repeat: false,
        }),
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &renderer,
        &mut clipboard::Null,
        &mut Shell::new(&mut messages),
        &bounds,
    );
    let mut focus = Focus(Vec::new());
    widget.operate(&mut tree, Layout::new(&node), &renderer, &mut focus);
    drop(reordered);
    assert_eq!(messages.len(), 1);
    let (recipient, value) = messages.remove(0);
    values[recipient] = value;
    eprintln!(
        "focus={:?}, recipient={recipient}, values={values:?}",
        focus.0
    );
    // Editable widget state is positional on a same-length swap in iced 0.14.
    assert_eq!(focus.0, [ids[0].clone()]);
    assert_eq!(recipient, 0);
    assert_eq!(values, ["aax", "bb"]);
    // The local model instead resolves the selected key against the new order.
    assert_eq!(selected_flags(after), [true, false]);
    assert_eq!(values[after[0]], "bb");
}
