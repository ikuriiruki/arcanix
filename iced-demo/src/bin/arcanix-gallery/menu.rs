use super::*;
use iced::{
    Point, Rectangle, Renderer, mouse,
    widget::{
        Action as CanvasAction,
        canvas::{self, Frame, Path, Stroke},
    },
};
use std::f32::consts::{FRAC_PI_4, TAU};
const LABELS: [&str; 8] = [
    "Таймер",
    "Погода",
    "Музыка",
    "Файлы",
    "Настройки",
    "Питание",
    "Поиск",
    "Календарь",
];
#[derive(Debug, Clone, Copy)]
pub enum Action {
    Hover(Option<usize>),
    Press(Option<usize>),
    Release(Option<usize>),
    Key(f32),
    Open(bool),
}
pub struct Wheel {
    hover: Option<usize>,
    pressed: Option<usize>,
    selected: usize,
    focus: usize,
    open: Tween,
    pop: [Tween; 8],
    selection: [Tween; 8],
}
impl Default for Wheel {
    fn default() -> Self {
        Self {
            hover: None,
            pressed: None,
            selected: 0,
            focus: 0,
            open: Tween::settled(1.),
            pop: [Tween::settled(0.); 8],
            selection: std::array::from_fn(|i| Tween::settled(if i == 0 { 1. } else { 0. })),
        }
    }
}
fn hit(p: Point, b: Rectangle, t: &ArcanixTheme) -> Option<usize> {
    let x = p.x - b.center_x();
    let y = p.y - b.center_y();
    let r = x.hypot(y);
    if r < t.n("menu.inner") || r > t.n("menu.radius") {
        return None;
    }
    let a = (x.atan2(-y) + FRAC_PI_4 / 2.).rem_euclid(TAU);
    let d = a % FRAC_PI_4;
    let gap = t.n("menu.gap").to_radians() / 2.;
    (d > gap && d < FRAC_PI_4 - gap).then_some((a / FRAC_PI_4) as usize % 8)
}
impl Wheel {
    pub fn running(&self, n: Instant) -> bool {
        self.open.running(n) || self.pop.iter().chain(&self.selection).any(|x| x.running(n))
    }
    pub fn update(&mut self, a: Action, t: &ArcanixTheme) {
        let now = Instant::now();
        if self.open.to == 0. && !matches!(a, Action::Open(_)) {
            return;
        }
        match a {
            Action::Open(on) => {
                self.open.target(
                    if on { 1. } else { 0. },
                    now,
                    t,
                    if on { "enter" } else { "exit" },
                    true,
                );
                self.pressed = None;
                self.hover = None
            }
            Action::Hover(h) => self.hover = h,
            Action::Press(h) => self.pressed = h,
            Action::Release(h) => {
                if let Some(i) = self.pressed.take()
                    && h == Some(i)
                {
                    self.selected = i;
                    self.focus = i
                }
            }
            Action::Key(d) => {
                if d == 0. {
                    self.selected = self.focus
                } else {
                    self.focus = (self.focus as i32 + d as i32).rem_euclid(8) as usize
                }
            }
        }
        for i in 0..8 {
            self.pop[i].target(
                if self.hover == Some(i) { 1. } else { 0. },
                now,
                t,
                "base",
                false,
            );
            self.selection[i].target(
                if self.selected == i { 1. } else { 0. },
                now,
                t,
                "base",
                false,
            )
        }
    }
    pub fn view(&self, t: &ArcanixTheme) -> El<'_> {
        let canvas = canvas::Canvas::new(Drawing(self, t.clone()))
            .width(Fill)
            .height(410);
        let el: El = if self.open.to == 0. {
            canvas.into()
        } else {
            menu(t, canvas.into(), |d| Msg::Menu(Action::Key(d)))
        };
        iced::widget::column![
            el,
            row![
                press(
                    t,
                    "open",
                    t.text("strong", "Открыть"),
                    Primary,
                    Some(Msg::Menu(Action::Open(true)))
                ),
                press(
                    t,
                    "hide",
                    t.text("strong", "Закрыть"),
                    Secondary,
                    Some(Msg::Menu(Action::Open(false)))
                )
            ]
            .spacing(12)
        ]
        .align_x(Center)
        .spacing(10)
        .into()
    }
}
struct Drawing<'a>(&'a Wheel, ArcanixTheme);
impl canvas::Program<Msg, ArcanixTheme> for Drawing<'_> {
    type State = ();
    fn update(
        &self,
        _: &mut (),
        e: &iced::Event,
        b: Rectangle,
        c: mouse::Cursor,
    ) -> Option<CanvasAction<Msg>> {
        if self.0.open.to == 0. {
            return None;
        }
        let h = c.position().and_then(|p| hit(p, b, &self.1));
        let a = match e {
            iced::Event::Mouse(mouse::Event::CursorMoved { .. }) if self.0.hover != h => {
                Action::Hover(h)
            }
            iced::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if h.is_some() => {
                Action::Press(h)
            }
            iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if self.0.pressed.is_some() =>
            {
                Action::Release(h)
            }
            _ => return None,
        };
        Some(CanvasAction::publish(Msg::Menu(a)))
    }
    fn draw(
        &self,
        _: &(),
        r: &Renderer,
        t: &ArcanixTheme,
        b: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut f = Frame::new(r, b.size());
        let w = self.0;
        let now = Instant::now();
        let a = w.open.value(now);
        if a <= 0. {
            return vec![];
        }
        let center = f.center();
        let scale = if reduced() || w.open.to == 0. {
            1.
        } else {
            1. - (1. - t.n("motion.scale")) * (1. - a)
        };
        let point = |theta: f32, d: f32| {
            Point::new(
                center.x + scale * d * theta.sin(),
                center.y - scale * d * theta.cos(),
            )
        };
        let icon = |f: &mut Frame, p: Point, i: usize, c: iced::Color| {
            let s = t.n("size.icon_menu") * scale;
            f.draw_svg(
                Rectangle {
                    x: p.x - s / 2.,
                    y: p.y - s / 2.,
                    width: s,
                    height: s,
                },
                iced::advanced::svg::Svg::new(t.handle(Icon::ALL[i]))
                    .color(c)
                    .opacity(a * c.a),
            );
        };
        for i in 0..8 {
            let theta = i as f32 * FRAC_PI_4;
            let half = (FRAC_PI_4 - t.n("menu.gap").to_radians()) / 2.;
            let pop = w.pop[i].value(now);
            let shift = if reduced() { 0. } else { pop * t.n("menu.pop") };
            let inner = t.n("menu.inner") + shift;
            let outer = t.n("menu.radius") + shift;
            let path = Path::new(|p| {
                let d = t.n("menu.corner");
                let l = theta - half;
                let h = theta + half;
                p.move_to(point(l, inner + d));
                p.line_to(point(l, outer - d));
                p.quadratic_curve_to(point(l, outer), point(l + d / outer, outer));
                for j in 1..=24 {
                    p.line_to(point(
                        l + d / outer + (h - l - 2. * d / outer) * j as f32 / 24.,
                        outer,
                    ))
                }
                p.quadratic_curve_to(point(h, outer), point(h, outer - d));
                p.line_to(point(h, inner + d));
                p.quadratic_curve_to(point(h, inner), point(h - d / inner, inner));
                for j in 1..=24 {
                    p.line_to(point(
                        h - d / inner - (h - l - 2. * d / inner) * j as f32 / 24.,
                        inner,
                    ))
                }
                p.quadratic_curve_to(point(l, inner), point(l, inner + d));
                p.close()
            });
            let c = if w.pressed == Some(i) {
                t.c("menu.pressed")
            } else {
                mix(
                    mix(t.c("menu.sector"), t.c("menu.hover"), pop),
                    t.c("menu.selected"),
                    w.selection[i].value(now),
                )
            };
            f.fill(&path, c.scale_alpha(a));
            if i == w.focus && w.focus != w.selected {
                f.stroke(
                    &path,
                    Stroke::default()
                        .with_width(2.)
                        .with_color(t.c("accent").scale_alpha(a)),
                )
            }
            icon(
                &mut f,
                point(theta, (inner + outer) / 2.),
                i,
                t.c(if w.selected == i {
                    "accent"
                } else {
                    "text.primary"
                }),
            )
        }
        let hub = Path::circle(center, (t.n("menu.inner") - 7.) * scale);
        f.fill(&hub, t.c("menu.hub").scale_alpha(a));
        f.stroke(
            &hub,
            Stroke::default().with_color(t.c("line").scale_alpha(a)),
        );
        let i = w.hover.unwrap_or(if w.focus != w.selected {
            w.focus
        } else {
            w.selected
        });
        icon(&mut f, point(0., 26.), i, t.c("accent"));
        for (label, y, role) in [
            (LABELS[i], 4., "strong"),
            (
                if i == w.selected {
                    "выбрано"
                } else {
                    "Enter — выбрать"
                },
                24.,
                "caption",
            ),
        ] {
            f.fill_text(canvas::Text {
                content: label.into(),
                position: Point::new(center.x, center.y + y * scale),
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                color: t
                    .c(if role == "strong" {
                        "text.primary"
                    } else {
                        "text.secondary"
                    })
                    .scale_alpha(a),
                font: t.font(role),
                size: (t.n(&format!("font.{role}.size")) * scale).into(),
                ..Default::default()
            })
        }
        vec![f.into_geometry()]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_regions() {
        let t = ArcanixTheme::default();
        let b = Rectangle::new(Point::ORIGIN, iced::Size::new(440., 440.));
        let at = |x, y| hit(Point::new(x, y), b, &t);
        assert_eq!(at(220., 220.), None);
        assert_eq!(at(220., 90.), Some(0));
        assert_eq!(at(350., 220.), Some(2));
        assert_eq!(at(220., 5.), None);
        assert_eq!(at(270., 99.), None)
    }
    #[test]
    fn menu_navigation() {
        let t = ArcanixTheme::default();
        let mut w = Wheel::default();
        for key in [-1., 0.] {
            w.update(Action::Key(key), &t)
        }
        assert_eq!(w.selected, 7);
        for key in [1., 1., 0.] {
            w.update(Action::Key(key), &t)
        }
        assert_eq!(w.selected, 1);
        w.update(Action::Open(false), &t);
        w.update(Action::Key(1.), &t);
        assert_eq!(w.focus, 1)
    }
    #[test]
    fn menu_mouse() {
        let t = ArcanixTheme::default();
        let mut w = Wheel::default();
        for dest in [None, Some(4), Some(3)] {
            w.update(Action::Press(Some(3)), &t);
            w.update(Action::Release(dest), &t);
            assert_eq!(w.selected, if dest == Some(3) { 3 } else { 0 });
            assert_eq!(w.pressed, None)
        }
    }
}
