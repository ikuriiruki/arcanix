use super::*;
use iced::{
    Background, Element, Event, Length, Rectangle, Renderer, Size,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, renderer,
        widget::{Id, Operation, Tree, operation::Focusable, tree},
    },
    keyboard::{Key, key::Named},
    widget::{Space, button, container, row},
};
use std::time::Instant;
type El<'a, M> = Element<'a, M, ArcanixTheme>;
#[derive(Default)]
struct State {
    id: Option<Id>,
    focused: bool,
    visible: bool,
    pressed: bool,
    hover: bool,
    pos: Option<Tween>,
    /// 0 = at rest, 1 = fully pressed (scaled to `interaction.press_scale`).
    press: Option<Tween>,
    blend: Option<(button::Style, button::Style, Tween)>,
}
/// Cancel an input sequence without synthesising any activation or losing
/// the model's keyboard focus. Gallery widgets keep their existing behaviour
/// unless a host explicitly runs this operation on the plugin subtree.
pub(crate) fn cancel_pointer() -> impl Operation {
    struct CancelPointer;
    impl Operation for CancelPointer {
        fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
            visit(self)
        }
        fn custom(&mut self, _: Option<&Id>, _: Rectangle, state: &mut dyn std::any::Any) {
            if let Some(state) = state.downcast_mut::<State>()
                && state.pressed
            {
                state.pressed = false;
                state.press = None;
                state.blend = None;
            }
        }
    }
    CancelPointer
}
impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }
    fn focus(&mut self) {
        self.focused = true;
        self.visible = true
    }
    fn unfocus(&mut self) {
        self.focused = false;
        self.visible = false
    }
}
#[derive(Clone, Copy)]
enum Kind {
    Press,
    Toggle(bool),
    Check(bool),
    Slide(f32, f32, f32, f32),
    Segments(usize, usize),
    Menu,
}
impl Kind {
    fn position(self) -> f32 {
        match self {
            Kind::Segments(_, i) => i as f32,
            Kind::Toggle(on) | Kind::Check(on) => u8::from(on) as f32,
            _ => 0.,
        }
    }
}
struct Control<'a, M> {
    id: Id,
    child: El<'a, M>,
    class: ButtonClass,
    kind: Kind,
    focus_on_press: bool,
    send: Option<Box<dyn Fn(f32) -> M + 'a>>,
    theme: ArcanixTheme,
}
fn control<'a, M: 'a>(
    t: &ArcanixTheme,
    id: impl Into<String>,
    child: El<'a, M>,
    class: ButtonClass,
    kind: Kind,
    focus_on_press: bool,
    send: Option<Box<dyn Fn(f32) -> M + 'a>>,
) -> El<'a, M> {
    Element::new(Control {
        id: Id::from(id.into()),
        child,
        class,
        kind,
        focus_on_press,
        send,
        theme: t.clone(),
    })
}
pub fn press<'a, M: Clone + 'a>(
    t: &ArcanixTheme,
    id: impl Into<String>,
    content: impl Into<El<'a, M>>,
    class: ButtonClass,
    msg: Option<M>,
) -> El<'a, M> {
    press_impl(t, id, content, class, msg, true)
}

/// Host chrome commands do not steal an independent content focus on
/// mouse-down, even if the click is subsequently cancelled.
pub fn chrome_press<'a, M: Clone + 'a>(
    t: &ArcanixTheme,
    id: impl Into<String>,
    content: impl Into<El<'a, M>>,
    msg: M,
) -> El<'a, M> {
    press_impl(t, id, content, ButtonClass::Ghost, Some(msg), false)
}

fn press_impl<'a, M: Clone + 'a>(
    t: &ArcanixTheme,
    id: impl Into<String>,
    content: impl Into<El<'a, M>>,
    class: ButtonClass,
    msg: Option<M>,
    focus_on_press: bool,
) -> El<'a, M> {
    let child = if matches!(class, ButtonClass::Swatch(..)) {
        container(content)
            .center_x(t.n("controls.swatch"))
            .center_y(t.n("controls.swatch"))
    } else {
        container(content)
            .padding([8, 14])
            .center_y(t.n("size.button"))
    };
    press_child(t, id, child.into(), class, msg, focus_on_press)
}
/// The same press behaviour with room for a 24 px tile and wrapping reset time.
/// A fixed-height button would squeeze the tile and clip the second line.
pub fn detail_press<'a, M: Clone + 'a>(
    t: &ArcanixTheme,
    id: impl Into<String>,
    content: impl Into<El<'a, M>>,
    selected: bool,
    msg: Option<M>,
) -> El<'a, M> {
    let child = container(content).padding([7, 6]);
    press_child(t, id, child.into(), ButtonClass::Row(selected), msg, true)
}
fn press_child<'a, M: Clone + 'a>(
    t: &ArcanixTheme,
    id: impl Into<String>,
    child: El<'a, M>,
    class: ButtonClass,
    msg: Option<M>,
    focus_on_press: bool,
) -> El<'a, M> {
    control(
        t,
        id,
        child,
        class,
        Kind::Press,
        focus_on_press,
        msg.map(|m| Box::new(move |_| m.clone()) as Box<dyn Fn(f32) -> M>),
    )
}
pub fn slider<'a, M: 'a>(
    t: &ArcanixTheme,
    id: impl Into<String>,
    lo: f32,
    hi: f32,
    value: f32,
    step: f32,
    f: impl Fn(f32) -> M + 'a,
) -> El<'a, M> {
    control(
        t,
        id,
        Space::new().width(Length::Fill).height(24).into(),
        ButtonClass::Ghost,
        Kind::Slide(lo, hi, value, step),
        true,
        Some(Box::new(f)),
    )
}
pub fn toggle<'a, M: Clone + 'a>(t: &ArcanixTheme, id: &str, on: bool, msg: M) -> El<'a, M> {
    control(
        t,
        id,
        Space::new()
            .width(t.n("controls.toggle_width"))
            .height(t.n("controls.toggle_height"))
            .into(),
        ButtonClass::Ghost,
        Kind::Toggle(on),
        true,
        Some(Box::new(move |_| msg.clone())),
    )
}
pub fn checkbox<'a, M: Clone + 'static>(
    t: &ArcanixTheme,
    id: &str,
    label: impl Into<String>,
    on: bool,
    msg: M,
) -> El<'a, M> {
    let d = t.n("controls.check");
    let child = row![
        Space::new().width(d).height(d),
        t.text("body", label.into())
    ]
    .spacing(8)
    .align_y(iced::Center);
    control(
        t,
        id,
        child.into(),
        ButtonClass::Ghost,
        Kind::Check(on),
        true,
        Some(Box::new(move |_| msg.clone())),
    )
}
pub const OPTIONS_PER_ROW: usize = 3;
pub fn option_rows<'a, M: 'a>(
    t: &ArcanixTheme,
    id: String,
    labels: Vec<String>,
    selected: usize,
    f: impl Fn(usize) -> M + 'a,
) -> El<'a, M> {
    option_rows_impl(t, id, labels, selected, f, true)
}

/// Host-owned options that leave content keyboard focus intact on a
/// pointer press, like chrome_press.
pub fn chrome_options<'a, M: 'a>(
    t: &ArcanixTheme,
    id: impl Into<String>,
    labels: Vec<String>,
    selected: usize,
    f: impl Fn(usize) -> M + 'a,
) -> El<'a, M> {
    option_rows_impl(t, id.into(), labels, selected, f, false)
}

fn option_rows_impl<'a, M: 'a>(
    t: &ArcanixTheme,
    id: String,
    labels: Vec<String>,
    selected: usize,
    f: impl Fn(usize) -> M + 'a,
    focus_on_press: bool,
) -> El<'a, M> {
    if labels.len() <= OPTIONS_PER_ROW {
        return segments_impl(t, id, labels, selected, f, focus_on_press);
    }
    let f = std::rc::Rc::new(f);
    let mut rows = iced::widget::Column::new().spacing(4);
    for (index, chunk) in labels.chunks(OPTIONS_PER_ROW).enumerate() {
        let start = index * OPTIONS_PER_ROW;
        let f = f.clone();
        rows = rows.push(segments_impl(
            t,
            format!("{id}-{index}"),
            chunk.to_vec(),
            selected
                .checked_sub(start)
                .unwrap_or(chunk.len())
                .min(chunk.len()),
            move |n| f(start + n),
            focus_on_press,
        ));
    }
    rows.into()
}
pub fn segments<'a, M: 'a>(
    t: &ArcanixTheme,
    id: impl Into<String>,
    labels: Vec<String>,
    selected: usize,
    f: impl Fn(usize) -> M + 'a,
) -> El<'a, M> {
    segments_impl(t, id, labels, selected, f, true)
}

fn segments_impl<'a, M: 'a>(
    t: &ArcanixTheme,
    id: impl Into<String>,
    labels: Vec<String>,
    selected: usize,
    f: impl Fn(usize) -> M + 'a,
    focus_on_press: bool,
) -> El<'a, M> {
    let count = labels.len();
    let mut r = row![];
    for l in labels {
        r = r.push(
            container(t.text("body", l))
                .center_x(Length::FillPortion(1))
                .center_y(t.n("controls.segment_height")),
        )
    }
    control(
        t,
        id,
        r.width(Length::Fill).into(),
        ButtonClass::Ghost,
        Kind::Segments(count, selected),
        focus_on_press,
        Some(Box::new(move |x| f(x as usize))),
    )
}
pub fn menu<'a, M: 'a>(
    t: &ArcanixTheme,
    canvas: El<'a, M>,
    f: impl Fn(f32) -> M + 'a,
) -> El<'a, M> {
    control(
        t,
        "wheel",
        canvas,
        ButtonClass::Ghost,
        Kind::Menu,
        true,
        Some(Box::new(f)),
    )
}
fn bg(s: button::Style) -> Color {
    if let Some(Background::Color(c)) = s.background {
        c
    } else {
        Color::TRANSPARENT
    }
}
fn sample(
    (a, b, tw): (button::Style, button::Style, Tween),
    now: Instant,
    k: ButtonClass,
) -> button::Style {
    let p = tw.value(now);
    let mut s = b;
    let c = mix(bg(a), bg(b), p);
    s.background = Some(c.into());
    s.text_color = if matches!(k, ButtonClass::Primary | ButtonClass::Glow) && c.a == 1. {
        on_accent(c)
    } else {
        mix(a.text_color, b.text_color, p)
    };
    s.shadow.color = mix(a.shadow.color, b.shadow.color, p);
    s.shadow.blur_radius = a.shadow.blur_radius + (b.shadow.blur_radius - a.shadow.blur_radius) * p;
    s.border.color = mix(a.border.color, b.border.color, p);
    s
}
fn stepped(lo: f32, hi: f32, step: f32, v: f32) -> f32 {
    (lo + ((v - lo) / step).round() * step).clamp(lo, hi)
}
impl<M> Widget<M, ArcanixTheme, Renderer> for Control<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State {
            id: Some(self.id.clone()),
            ..Default::default()
        })
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }
    fn diff(&self, t: &mut Tree) {
        t.diff_children(std::slice::from_ref(&self.child));
        let state = t.state.downcast_mut::<State>();
        if state.id.as_ref() != Some(&self.id) {
            *state = State {
                id: Some(self.id.clone()),
                ..Default::default()
            };
        }
        if self.send.is_none() {
            t.state.downcast_mut::<State>().unfocus()
        }
    }
    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }
    fn layout(&mut self, t: &mut Tree, r: &Renderer, l: &layout::Limits) -> layout::Node {
        self.child.as_widget_mut().layout(&mut t.children[0], r, l)
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, _: &Renderer, op: &mut dyn Operation) {
        let state = t.state.downcast_mut::<State>();
        op.custom(Some(&self.id), l.bounds(), state);
        if self.send.is_some() {
            op.focusable(Some(&self.id), l.bounds(), state)
        }
    }
    fn update(
        &mut self,
        t: &mut Tree,
        e: &Event,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        r: &Renderer,
        clip: &mut dyn Clipboard,
        sh: &mut Shell<'_, M>,
        vp: &Rectangle,
    ) {
        let b = l.bounds();
        let s = t.state.downcast_mut::<State>();
        let now = Instant::now();
        let inside = cursor.is_over(b) && cursor.is_over(*vp);
        if matches!(self.kind, Kind::Menu) {
            self.child
                .as_widget_mut()
                .update(&mut t.children[0], e, l, cursor, r, clip, sh, vp)
        }
        let mut action = None;
        if let Some(send) = &self.send {
            s.hover = inside;
            match e {
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                    s.focused = inside && self.focus_on_press;
                    s.visible = false;
                    s.pressed = inside;
                    if inside {
                        sh.capture_event();
                        sh.request_redraw()
                    }
                }
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                    if s.pressed && inside && !matches!(self.kind, Kind::Slide(..) | Kind::Menu) {
                        action = Some(match self.kind {
                            Kind::Segments(n, _) => {
                                ((cursor.position().unwrap().x - b.x) / b.width * n as f32)
                                    .floor()
                                    .min((n - 1) as f32)
                            }
                            _ => 0.,
                        })
                    }
                    s.pressed = false
                }
                Event::Window(iced::window::Event::Unfocused) => s.pressed = false,
                Event::Mouse(mouse::Event::CursorLeft) if !self.focus_on_press => s.pressed = false,
                Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Escape | Named::Tab),
                    ..
                }) if !self.focus_on_press => s.pressed = false,
                Event::Keyboard(iced::keyboard::Event::KeyPressed {
                    key: Key::Named(key),
                    ..
                }) if s.focused => {
                    use Named::*;
                    let d = match key {
                        ArrowLeft | ArrowDown => -1.,
                        ArrowRight | ArrowUp => 1.,
                        _ => 0.,
                    };
                    action = match self.kind {
                        Kind::Slide(lo, hi, v, step) => match key {
                            Home => Some(lo),
                            End => Some(hi),
                            _ if d != 0. => Some(stepped(lo, hi, step, v + d * step)),
                            _ => None,
                        },
                        Kind::Segments(n, i) if d != 0. => {
                            Some((i as f32 + d).clamp(0., (n - 1) as f32))
                        }
                        Kind::Menu if d != 0. => Some(d),
                        _ if matches!(key, Space | Enter) => Some(0.),
                        _ => None,
                    }
                }
                _ => {}
            }
            if let Kind::Slide(lo, hi, _, step) = self.kind
                && s.pressed
                && matches!(e, Event::Mouse(_))
                && let Some(p) = cursor.position()
            {
                action = Some(stepped(
                    lo,
                    hi,
                    step,
                    lo + (hi - lo) * (p.x - b.x - 7.) / (b.width - 14.).max(1.),
                ))
            }
            if let Some(v) = action {
                sh.publish(send(v));
                sh.capture_event()
            }
        }
        let status = if self.send.is_none() {
            button::Status::Disabled
        } else if s.pressed && inside {
            button::Status::Pressed
        } else if inside {
            button::Status::Hovered
        } else {
            button::Status::Active
        };
        let goal = button::Catalog::style(&self.theme, &self.class, status);
        if s.blend.is_none_or(|(_, b, _)| b != goal) {
            let a = s.blend.map(|x| sample(x, now, self.class)).unwrap_or(goal);
            let mut tw = Tween::settled(0.);
            tw.target(1., now, &self.theme, "fast", false);
            s.blend = Some((a, goal, tw));
            sh.request_redraw()
        }
        let pos = self.kind.position();
        let tw = s.pos.get_or_insert(Tween::settled(pos));
        tw.target(pos, now, &self.theme, "base", false);
        let running = tw.running(now);
        let down = f32::from(u8::from(status == button::Status::Pressed));
        let press = s.press.get_or_insert(Tween::settled(down));
        press.target(down, now, &self.theme, "fast", false);
        if running || press.running(now) || s.blend.unwrap().2.running(now) {
            sh.request_redraw()
        }
    }
    fn mouse_interaction(
        &self,
        _: &Tree,
        l: Layout<'_>,
        c: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if self.send.is_some() && c.is_over(l.bounds()) {
            mouse::Interaction::Pointer
        } else {
            Default::default()
        }
    }
    fn draw(
        &self,
        t: &Tree,
        r: &mut Renderer,
        th: &ArcanixTheme,
        _: &renderer::Style,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        vp: &Rectangle,
    ) {
        let b = l.bounds();
        let st = t.state.downcast_ref::<State>();
        let now = Instant::now();
        let pos = st
            .pos
            .map(|x| x.value(now))
            .unwrap_or_else(|| self.kind.position());
        let a = th.c("accent");
        let quad = |r: &mut Renderer, bounds: Rectangle, c: Color, rad: f32| {
            r.fill_quad(
                renderer::Quad {
                    bounds,
                    border: iced::Border::default().rounded(rad),
                    ..Default::default()
                },
                c,
            )
        };
        let child = |r: &mut Renderer, text_color| {
            self.child.as_widget().draw(
                &t.children[0],
                r,
                th,
                &renderer::Style { text_color },
                l,
                cursor,
                vp,
            )
        };
        if st.visible && st.focused {
            r.fill_quad(
                renderer::Quad {
                    bounds: b.expand(th.n("interaction.focus") + th.n("interaction.focus_gap")),
                    border: border(
                        a,
                        th.n("interaction.focus"),
                        th.n("radius.button") + th.n("interaction.focus_gap"),
                    ),
                    ..Default::default()
                },
                Color::TRANSPARENT,
            )
        }
        match self.kind {
            Kind::Menu => child(r, a),
            Kind::Press => {
                let s = st
                    .blend
                    .map(|x| sample(x, now, self.class))
                    .unwrap_or_else(|| {
                        button::Catalog::style(th, &self.class, button::Status::Active)
                    });
                // Only the body shrinks. Text glyphs snap to whole pixels, so
                // transforming them makes the label hop by a pixel mid-press;
                // 3 % of a 14 px label is invisible anyway.
                let k = st.press.map_or(0., |x| x.value(now));
                let scale = if reduced() {
                    1.
                } else {
                    1. - (1. - th.n("interaction.press_scale")) * k
                };
                let (w, h) = (b.width * scale, b.height * scale);
                let mut border = s.border;
                border.radius = border.radius * scale;
                r.fill_quad(
                    renderer::Quad {
                        bounds: Rectangle {
                            x: b.center_x() - w / 2.,
                            y: b.center_y() - h / 2.,
                            width: w,
                            height: h,
                        },
                        border,
                        shadow: s.shadow,
                        ..Default::default()
                    },
                    bg(s),
                );
                child(r, s.text_color)
            }
            Kind::Check(_) => {
                use iced::advanced::svg::{Renderer as _, Svg};
                let d = th.n("controls.check");
                let bounds = Rectangle {
                    x: b.x,
                    y: b.center_y() - d / 2.,
                    width: d,
                    height: d,
                };
                // Snap the box to physical pixels so both edges anti-alias alike.
                r.fill_quad(
                    renderer::Quad {
                        bounds,
                        border: iced::Border::default().rounded(th.n("controls.check_radius")),
                        snap: true,
                        ..Default::default()
                    },
                    mix(th.c("surface.control"), a, pos),
                );
                if pos > 0. {
                    r.draw_svg(
                        Svg::new(bold_check()).color(on_accent(a)).opacity(pos),
                        bounds.shrink(d / 9.),
                        *vp,
                    )
                }
                child(r, th.c("text.primary"))
            }
            Kind::Toggle(_) => {
                let d = th.n("controls.knob");
                let pad = (b.height - d) / 2.;
                quad(r, b, mix(th.c("controls.off"), a, pos), b.height / 2.);
                quad(
                    r,
                    Rectangle {
                        x: b.x + pad + (b.width - b.height) * pos,
                        y: b.y + pad,
                        width: d,
                        height: d,
                    },
                    th.c("controls.handle"),
                    d / 2.,
                )
            }
            Kind::Slide(lo, hi, v, _) => {
                let d = th.n("size.handle");
                let w = (b.width - d) * (v - lo) / (hi - lo);
                let h = th.n("size.track");
                let track = Rectangle {
                    x: b.x + d / 2.,
                    y: b.center_y() - h / 2.,
                    width: b.width - d,
                    height: h,
                };
                quad(r, track, th.c("controls.slider_track"), h);
                quad(r, Rectangle { width: w, ..track }, a, h);
                quad(
                    r,
                    Rectangle {
                        x: b.x + w,
                        y: b.center_y() - d / 2.,
                        width: d,
                        height: d,
                    },
                    th.c("controls.handle"),
                    d,
                )
            }
            Kind::Segments(n, selected) => {
                let w = b.width / n as f32;
                let pill = Rectangle {
                    x: b.x + pos * w,
                    width: w,
                    ..b
                };
                let rad = th.n("radius.button").min(b.height / 2.);
                quad(r, b, th.c("controls.segment_track"), rad);
                if selected >= n {
                    child(r, th.c("text.secondary"));
                    return;
                }
                quad(r, pill, a, rad);
                // iced clips text to rectangles. During travel, use complementary
                // horizontal strips at the rounded ends of the moving pill.
                let moving = st.pos.is_some_and(|tw| tw.running(now));
                let rows = if moving { b.height.ceil() as usize } else { 1 };
                let h = b.height / rows as f32;
                for line in 0..rows {
                    let y = b.y + line as f32 * h;
                    let inset = rounded_inset(rad, y + h / 2. - b.y, b.height);
                    let left = pill.x + inset;
                    let right = pill.x + w - inset;
                    for (x, end, c) in [
                        (b.x, left, th.c("text.secondary")),
                        (left, right, on_accent(a)),
                        (right, b.x + b.width, th.c("text.secondary")),
                    ] {
                        let area = Rectangle {
                            x,
                            y,
                            width: end - x,
                            height: h,
                        };
                        if end > x
                            && let Some(clip) = area.intersection(vp)
                        {
                            r.with_layer(clip, |r| child(r, c));
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn slider_keys() {
    assert_eq!(stepped(0.5, 3., 0.1, 3.05), 3.);
    assert_eq!(stepped(0.5, 3., 0.1, 0.), 0.5)
}
#[test]
fn intermediate_contrast() {
    use iced::widget::button::{Catalog, Status};
    let mut t = <ArcanixTheme as Default>::default();
    let now = Instant::now();
    for i in 0..=255 {
        t.set(
            "accent",
            serde_json::json!(format!("#{i:02X}{i:02X}{i:02X}")),
        )
        .unwrap();
        let style = |s| Catalog::style(&t, &ButtonClass::Primary, s);
        for j in 0..=100 {
            let s = sample(
                (
                    style(Status::Active),
                    style(Status::Pressed),
                    Tween::settled(j as f32 / 100.),
                ),
                now,
                ButtonClass::Primary,
            );
            assert!(contrast(bg(s), s.text_color) >= 4.5)
        }
    }
}
#[test]
fn focus_state() {
    let mut f = State::default();
    f.focus();
    assert!(f.visible && f.is_focused());
    f.unfocus();
    assert!(!f.visible && !f.is_focused());
}

/// The theme stroke is tuned for 16–24 px icons; inside an 18 px box it reads
/// as a hairline, so the checkbox mark gets its own heavier stroke.
fn bold_check() -> iced::widget::svg::Handle {
    static H: std::sync::OnceLock<iced::widget::svg::Handle> = std::sync::OnceLock::new();
    H.get_or_init(|| {
        iced::widget::svg::Handle::from_memory(
            ICONS[Icon::Check as usize]
                .replace("stroke-width=\"2\"", "stroke-width=\"3\"")
                .into_bytes(),
        )
    })
    .clone()
}
#[test]
fn mix_from_transparent_keeps_hue() {
    let white = Color::from_rgba(1., 1., 1., 0.08);
    let m = mix(Color::TRANSPARENT, white, 0.5);
    assert_eq!((m.r, m.g, m.b), (1., 1., 1.));
    assert!((m.a - 0.04).abs() < 1e-6);
    assert_eq!(
        mix(Color::TRANSPARENT, Color::TRANSPARENT, 0.5),
        Color::TRANSPARENT
    );
}
enum Glyph {
    Theme(Icon),
    Asset(iced::widget::svg::Handle),
}
struct InheritedIcon(Glyph, f32);
pub fn glyph<'a, M: 'a>(icon: Icon, size: f32) -> El<'a, M> {
    Element::new(InheritedIcon(Glyph::Theme(icon), size))
}
/// Bounded, already vetted package artwork keeps its own colours. The
/// regular themed SVG catalog tints the whole image like a monochrome icon.
pub(crate) fn asset_glyph<'a, M: 'a>(handle: iced::widget::svg::Handle, size: f32) -> El<'a, M> {
    Element::new(InheritedIcon(Glyph::Asset(handle), size))
}
impl<M> Widget<M, ArcanixTheme, Renderer> for InheritedIcon {
    fn size(&self) -> Size<Length> {
        Size::new(self.1.into(), self.1.into())
    }
    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(self.1, self.1, Size::ZERO))
    }
    fn draw(
        &self,
        _: &Tree,
        r: &mut Renderer,
        t: &ArcanixTheme,
        style: &renderer::Style,
        l: Layout<'_>,
        _: mouse::Cursor,
        vp: &Rectangle,
    ) {
        use iced::advanced::svg::{Renderer as _, Svg};
        let svg = match &self.0 {
            Glyph::Theme(icon) => {
                let c = style.text_color;
                Svg::new(t.handle(*icon))
                    .color(Color { a: 1., ..c })
                    .opacity(c.a)
            }
            Glyph::Asset(handle) => Svg::new(handle.clone()),
        };
        r.draw_svg(svg, l.bounds(), *vp);
    }
}

fn rounded_inset(radius: f32, y: f32, height: f32) -> f32 {
    let dy = (radius - y.min(height - y)).max(0.);
    radius - (radius * radius - dy * dy).max(0.).sqrt()
}
#[test]
fn segment_mask() {
    assert_eq!(rounded_inset(18., 18., 36.), 0.);
    assert_eq!(rounded_inset(18., 0., 36.), 18.);
    assert_eq!(rounded_inset(18., 7., 36.), rounded_inset(18., 29., 36.))
}
pub fn backdrop<'a, M: 'a>(t: &ArcanixTheme, key: &str, content: El<'a, M>) -> El<'a, M> {
    backdrop_alpha(t, key, content, 1.)
}
pub fn backdrop_alpha<'a, M: 'a>(
    t: &ArcanixTheme,
    key: &str,
    mut content: El<'a, M>,
    opacity: f32,
) -> El<'a, M> {
    use super::Background as Bg;
    use iced::Length::Fill;
    let Some(bg) = t.file.backgrounds.get(key) else {
        return content;
    };
    match bg {
        Bg::Solid { color } => container(content)
            .class(Surface::Tile(hex(color).unwrap().scale_alpha(opacity)))
            .into(),
        Bg::Washes { base, layers } => {
            for (a, c) in layers {
                content = container(content)
                    .class(Surface::Wash(*a, hex(c).unwrap().scale_alpha(opacity)))
                    .into()
            }
            container(content)
                .class(Surface::Tile(hex(base).unwrap().scale_alpha(opacity)))
                .into()
        }
        Bg::Image { fit, .. } => {
            let Some(h) = t.assets.images.get(key) else {
                return content;
            };
            iced::widget::stack![content]
                .push_under(
                    iced::widget::image(h.clone())
                        .opacity(opacity)
                        .border_radius(if key == "card" {
                            t.n("radius.control")
                        } else {
                            0.
                        })
                        .width(Fill)
                        .height(Fill)
                        .content_fit(match fit {
                            Fit::Contain => iced::ContentFit::Contain,
                            Fit::Cover => iced::ContentFit::Cover,
                        }),
                )
                .clip(true)
                .into()
        }
    }
}
