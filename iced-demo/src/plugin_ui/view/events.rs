//! Bridge actual iced input phases to model-owned focus and one-shot grants.
//! A DS press completion is used only for the mouse-up half. Its ordinary
//! keyboard callback (on key-down) is never used for a click handler.
use super::*;
use crate::plugin_ui::Epoch;
use crate::theme::widget::cancel_pointer;
use iced::{
    Event, Length, Rectangle, Renderer, Size,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse, renderer,
        widget::{Id, Operation, Tree, operation::Focusable, tree},
    },
    keyboard::{self, Key, key::Named},
};
use std::rc::Rc;

#[derive(Clone, Debug)]
pub enum UiMsg {
    Press(FocusKey, Activation),
    Release(FocusKey, Activation),
    Cancel,
    Blur,
    Focus(FocusKey),
    Traverse(bool),
    Input(FocusKey, Value),
    Numeric(FocusKey, String),
}

impl UiMsg {
    /// Pass the message's original epoch in cx. A rejected release must
    /// never be retried as a grantless handler: even that can mutate locals.
    pub fn dispatch(
        self,
        state: &mut WindowState,
        pkg: &Package,
        cx: &RunContext<'_>,
        ui: &ViewState,
    ) -> Result<Option<Effect>> {
        let e = cx.epoch;
        if !state.accepts_event(pkg, e) {
            return Ok(None);
        }
        let effect = match self {
            Self::Cancel => {
                state.cancel();
                ui.cancel_pointer();
                None
            }
            Self::Blur => {
                state.blur();
                ui.cancel_pointer();
                None
            }
            Self::Focus(id) => {
                state.set_focus(&id, e);
                None
            }
            Self::Traverse(reverse) => {
                state.focus_next(reverse);
                ui.cancel_pointer();
                None
            }
            Self::Press(id, source) => {
                state.press(&id, e, source, false);
                None
            }
            Self::Release(id, source) => {
                if let Some(gesture) = state.release(&id, e, source)
                    && let Some(h) = state.handler(&id)
                {
                    state.run(pkg, &h, Some(gesture), cx)?
                } else {
                    None
                }
            }
            Self::Input(id, value) => {
                state.edit(&id, value, pkg, cx)?;
                None
            }
            Self::Numeric(id, text) => {
                if text.len() <= super::super::limits::DATA_STRING
                    && text.bytes().all(|c| {
                        c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+' | b'e' | b'E')
                    })
                    && let Some((binding, current)) = state.numeric_input(&id)
                {
                    let key = binding.map(str::to_owned);
                    state.set_focus(&id, e);
                    // Preserve empty, sign-only, trailing radix point and
                    // incomplete exponents in the draft; never send them to
                    // the typed binding or grant an effect.
                    let parsed = if text.ends_with('.') {
                        None
                    } else {
                        text.parse::<f64>().ok().filter(|v| v.is_finite())
                    };
                    let mut basis = current;
                    if let Some(value) = parsed
                        && value != current
                    {
                        state.edit(&id, Value::from(value), pkg, cx)?;
                        if let Some(key) = key {
                            // A change handler can explicitly override the
                            // bound value; don't obscure it with the draft.
                            let resolved = state.local.get(&key).and_then(Value::as_f64);
                            if resolved != Some(value) {
                                ui.clear_draft(None);
                                return Ok(None);
                            }
                            basis = value;
                        }
                    }
                    ui.set_draft(id, e.clone(), basis, text);
                }
                None
            }
        };
        ui.clear_draft(state.focus.as_ref());
        Ok(effect)
    }
}

pub(super) fn on_release(n: &VNode) -> Option<UiMsg> {
    (n.props.get(stringify!(enabled)).and_then(Value::as_bool) == Some(true)
        && !n.events.is_empty())
    .then(|| UiMsg::Release(n.id.clone(), Activation::Pointer))
}

struct Target<'a> {
    n: &'a VNode,
    enabled: bool,
    focused: bool,
    click: bool,
    drag: bool,
    epoch: Option<&'a Epoch>,
}

/// An equal-size reorder in iced 0.14 can retain a widget tree by index.
/// Recreate the local widget state for changed keys (including animations
/// and any in-flight pointer), then restore focus from the accepted model.
struct Gate<'a> {
    child: El<'a>,
    identity: Option<u64>,
    target: Option<Target<'a>>,
    ui: Option<&'a ViewState>,
}
pub(super) fn window<'a>(child: El<'a>, ui: &'a ViewState) -> El<'a> {
    Element::new(Gate {
        child,
        identity: None,
        target: None,
        ui: Some(ui),
    })
}

pub(super) fn control<'a>(
    child: El<'a>,
    n: &'a VNode,
    key: u64,
    state: &'a WindowState,
    ui: &'a ViewState,
) -> El<'a> {
    let enabled = state.interactive(&n.id);
    let allowed = n
        .props
        .get(stringify!(enabled))
        .is_none_or(|v| v.as_bool() == Some(true));
    let focused = allowed && state.focus.as_ref() == Some(&n.id);
    let click = matches!(n.el, stringify!(button) | stringify!(detail));
    Element::new(Gate {
        child,
        identity: Some(key),
        target: Some(Target {
            n,
            enabled,
            focused,
            click,
            drag: allowed && n.el == stringify!(slider),
            epoch: state.epoch(),
        }),
        ui: Some(ui),
    })
}
pub(super) fn keyed<'a>(child: El<'a>, key: u64) -> El<'a> {
    Element::new(Gate {
        child,
        identity: Some(key),
        target: None,
        ui: None,
    })
}

#[derive(Default)]
struct GateState {
    key: Option<u64>,
    epoch: Option<Epoch>,
    pointer: Option<Rc<()>>,
}

impl Gate<'_> {
    fn reset_if_needed(&self, state: &mut GateState) -> bool {
        let (Some(target), Some(ui)) = (&self.target, self.ui) else {
            return false;
        };
        let stamp = ui.pointer();
        let pointer_changed = state
            .pointer
            .as_ref()
            .is_some_and(|p| !Rc::ptr_eq(p, &stamp));
        let current = target.epoch;
        let old = state.epoch.as_ref();
        // Clicks always belong to exactly one epoch. A slider may keep the
        // physical drag through a local re-render of the same snapshot.
        let epoch_changed = current != old
            && (!target.drag || !old.zip(current).is_some_and(|(a, b)| a.same_data(b)));
        state.pointer = Some(stamp);
        if current != old {
            state.epoch = current.cloned()
        }
        pointer_changed || epoch_changed || (!target.enabled && !target.drag)
    }
}

// A long select can be rendered by several DS option rows. It is
// still one logical focus target: outline only the row owning its value.
struct Restore {
    index: usize,
    selected: Option<usize>,
}
impl Restore {
    fn new(target: &Target<'_>) -> Self {
        let selected = target.focused.then(|| {
            let n = target.n;
            if n.el != stringify!(select) {
                return 0;
            }
            n.props
                .get(stringify!(values))
                .and_then(Value::as_array)
                .and_then(|values| {
                    values
                        .iter()
                        .position(|v| Some(v) == n.props.get(stringify!(value)))
                })
                .unwrap_or_default()
                / crate::theme::widget::OPTIONS_PER_ROW
        });
        Self { index: 0, selected }
    }
}
impl Operation for Restore {
    fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
        visit(self)
    }
    fn focusable(&mut self, _: Option<&Id>, _: Rectangle, state: &mut dyn Focusable) {
        let focused = self.selected == Some(self.index);
        self.index += 1;
        match (focused, state.is_focused()) {
            (true, false) => state.focus(),
            (false, true) => state.unfocus(),
            _ => {}
        }
    }
}

fn activation(key: &Key) -> Option<Activation> {
    match key {
        Key::Named(Named::Enter) => Some(Activation::Enter),
        Key::Named(Named::Space) => Some(Activation::Space),
        _ => None,
    }
}
impl Widget<UiMsg, ArcanixTheme, Renderer> for Gate<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<GateState>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(GateState {
            key: self.identity,
            ..Default::default()
        })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }
    fn diff(&self, t: &mut Tree) {
        let state = t.state.downcast_mut::<GateState>();
        if state.key != self.identity {
            *state = GateState {
                key: self.identity,
                ..Default::default()
            };
            t.children = self.children();
        } else {
            t.diff_children(std::slice::from_ref(&self.child))
        }
    }
    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }
    fn layout(&mut self, t: &mut Tree, r: &Renderer, limits: &layout::Limits) -> layout::Node {
        let state = t.state.downcast_mut::<GateState>();
        let reset = self.reset_if_needed(state);
        let child = self.child.as_widget_mut();
        let node = child.layout(&mut t.children[0], r, limits);
        if reset {
            child.operate(
                &mut t.children[0],
                Layout::new(&node),
                r,
                &mut cancel_pointer(),
            );
        }
        if let Some(target) = &self.target {
            child.operate(
                &mut t.children[0],
                Layout::new(&node),
                r,
                &mut Restore::new(target),
            );
        }
        node
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, r: &Renderer, op: &mut dyn Operation) {
        if self.target.as_ref().is_none_or(|a| a.enabled) {
            self.child
                .as_widget_mut()
                .operate(&mut t.children[0], l, r, op)
        }
    }
    fn mouse_interaction(
        &self,
        t: &Tree,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        vp: &Rectangle,
        r: &Renderer,
    ) -> mouse::Interaction {
        if self.target.as_ref().is_some_and(|a| !a.enabled) {
            return mouse::Interaction::default();
        }
        self.child
            .as_widget()
            .mouse_interaction(&t.children[0], l, cursor, vp, r)
    }
    fn draw(
        &self,
        t: &Tree,
        r: &mut Renderer,
        theme: &ArcanixTheme,
        style: &renderer::Style,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        vp: &Rectangle,
    ) {
        self.child
            .as_widget()
            .draw(&t.children[0], r, theme, style, l, cursor, vp)
    }

    fn update(
        &mut self,
        t: &mut Tree,
        event: &Event,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        r: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, UiMsg>,
        vp: &Rectangle,
    ) {
        let mouse_down = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        );
        let mouse_up = matches!(
            event,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
        );
        let state = t.state.downcast_mut::<GateState>();
        let reset = self.reset_if_needed(state);
        let child = self.child.as_widget_mut();
        if reset {
            child.operate(&mut t.children[0], l, r, &mut cancel_pointer());
            shell.request_redraw()
        }
        if self.identity.is_none()
            && let Some(ui) = self.ui
        {
            match event {
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Tab),
                    modifiers,
                    repeat,
                    ..
                }) => {
                    if !repeat {
                        shell.publish(UiMsg::Traverse(modifiers.shift()))
                    }
                    ui.cancel_pointer();
                    shell.invalidate_layout();
                    shell.capture_event();
                    return;
                }
                Event::Window(iced::window::Event::Unfocused) => {
                    ui.cancel_pointer();
                    shell.invalidate_layout();
                    shell.publish(UiMsg::Blur)
                }
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Escape),
                    ..
                })
                | Event::Mouse(mouse::Event::CursorLeft)
                | Event::Touch(iced::touch::Event::FingerLost { .. }) => {
                    ui.cancel_pointer();
                    shell.invalidate_layout();
                    shell.publish(UiMsg::Cancel)
                }
                _ => {}
            }
            if mouse_down || mouse_up {
                if mouse_down {
                    ui.cancel_pointer()
                }
                let mut messages = vec![];
                let mut inner = Shell::new(&mut messages);
                child.update(
                    &mut t.children[0],
                    event,
                    l,
                    cursor,
                    r,
                    clipboard,
                    &mut inner,
                    vp,
                );
                // No eligible target accepted a down or completed a release.
                if inner.is_empty() {
                    // Clicking host controls outside the template cancels
                    // the gesture but must not detach the logical row focus
                    // (e.g. when changing languages). Window focus loss
                    // still sends Blur unconditionally above.
                    shell.publish(
                        if mouse_down && cursor.is_over(l.bounds()) && cursor.is_over(*vp) {
                            UiMsg::Blur
                        } else {
                            UiMsg::Cancel
                        },
                    )
                }
                shell.merge(inner, |m| m);
                if mouse_up {
                    // Also covers release outside the control or while a
                    // stale image is on screen and commands are disabled.
                    ui.cancel_pointer();
                    shell.invalidate_layout();
                }
                return;
            }
        }
        if let Some(target) = &self.target {
            if !target.enabled {
                return;
            }
            let id = &target.n.id;
            let inside = cursor.is_over(l.bounds()) && cursor.is_over(*vp);
            if mouse_down && inside {
                shell.publish(if target.click {
                    UiMsg::Press(id.clone(), Activation::Pointer)
                } else {
                    UiMsg::Focus(id.clone())
                });
            }
            if let Event::Keyboard(key) = event {
                if !target.focused {
                    return;
                }
                if target.click {
                    match key {
                        keyboard::Event::KeyPressed {
                            key, repeat: false, ..
                        } if let Some(source) = activation(key) => {
                            shell.publish(UiMsg::Press(id.clone(), source));
                            shell.capture_event();
                        }
                        keyboard::Event::KeyReleased { key, .. }
                            if let Some(source) = activation(key) =>
                        {
                            shell.publish(UiMsg::Release(id.clone(), source));
                            shell.capture_event();
                        }
                        _ => {}
                    }
                    return;
                }
                if let keyboard::Event::KeyPressed { key, repeat, .. } = key {
                    if *repeat && activation(key).is_some() && target.n.el != stringify!(input) {
                        return;
                    }
                    if matches!(target.n.el, stringify!(segments) | stringify!(select)) {
                        if let Some(values) = target
                            .n
                            .props
                            .get(stringify!(values))
                            .and_then(Value::as_array)
                            && let Some(i) = values
                                .iter()
                                .position(|v| Some(v) == target.n.props.get(stringify!(value)))
                        {
                            let next = match key {
                                Key::Named(Named::ArrowRight | Named::ArrowUp) => i + 1,
                                Key::Named(Named::ArrowLeft | Named::ArrowDown) => {
                                    i.saturating_sub(1)
                                }
                                _ => return,
                            };
                            if let Some(v) = values.get(next) {
                                shell.publish(UiMsg::Input(id.clone(), v.clone()));
                                shell.capture_event();
                            }
                        }
                        return;
                    }
                }
            }
        }
        child.update(
            &mut t.children[0],
            event,
            l,
            cursor,
            r,
            clipboard,
            shell,
            vp,
        )
    }
}
