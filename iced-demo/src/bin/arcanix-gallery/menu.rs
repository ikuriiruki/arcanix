use super::*;
use iced::{
    Point, Rectangle, Renderer, mouse,
    widget::{
        Action as CanvasAction,
        canvas::{self, Frame, Path, Stroke},
    },
};
use std::{
    f32::consts::{FRAC_PI_4, PI, TAU},
    sync::OnceLock,
};
type Branch = &'static [(&'static str, &'static [&'static str])];
/// Eight first-level items. Each unfolds a ring of its own further out, and some
/// of those unfold a third ring.
const MENU: [(&str, Branch); 8] = [
    (
        "menu-timer",
        &[
            ("menu-seconds", &[]),
            ("menu-countdown", &[]),
            ("menu-pomodoro", &[]),
        ],
    ),
    (
        "menu-weather",
        &[
            ("menu-now", &[]),
            ("menu-tomorrow", &[]),
            ("menu-week", &[]),
        ],
    ),
    (
        "menu-music",
        &[
            ("menu-play", &[]),
            (
                "menu-playlists",
                &["menu-favourites", "menu-recent", "menu-radio"],
            ),
            ("menu-audio", &[]),
        ],
    ),
    (
        "menu-files",
        &[
            ("menu-recent-files", &[]),
            ("menu-downloads", &[]),
            ("menu-cloud", &["menu-sync", "menu-shared"]),
        ],
    ),
    (
        "menu-settings",
        &[
            ("menu-display", &[]),
            ("menu-audio", &[]),
            ("menu-network", &["Wi-Fi", "BT", "VPN"]),
            ("menu-theme", &[]),
        ],
    ),
    (
        "menu-power",
        &[
            ("menu-sleep", &[]),
            ("menu-restart", &[]),
            ("menu-off", &[]),
        ],
    ),
    (
        "menu-search",
        &[("menu-files", &[]), ("menu-apps", &[]), ("menu-web", &[])],
    ),
    (
        "menu-calendar",
        &[("menu-today", &[]), ("menu-week", &[]), ("menu-month", &[])],
    ),
];
/// Flattened [`MENU`]; the first-level items are ids 0..8.
struct Node {
    label: &'static str,
    parent: Option<usize>,
    depth: usize,
    kids: Vec<usize>,
}
fn nodes() -> &'static [Node] {
    static N: OnceLock<Vec<Node>> = OnceLock::new();
    N.get_or_init(|| {
        let mut n: Vec<Node> = MENU
            .iter()
            .map(|(label, _)| Node {
                label,
                parent: None,
                depth: 0,
                kids: vec![],
            })
            .collect();
        let add = |n: &mut Vec<Node>, label: &'static str, parent: usize| {
            let id = n.len();
            let depth = n[parent].depth + 1;
            n.push(Node {
                label,
                parent: Some(parent),
                depth,
                kids: vec![],
            });
            n[parent].kids.push(id);
            id
        };
        for (i, (_, kids)) in MENU.iter().enumerate() {
            for (label, grand) in *kids {
                let id = add(&mut n, label, i);
                for g in *grand {
                    add(&mut n, g, id);
                }
            }
        }
        n
    })
}
/// The node and its ancestors, innermost last.
fn chain(id: usize) -> impl Iterator<Item = usize> {
    std::iter::successors(Some(id), |&i| nodes()[i].parent)
}
fn root(id: usize) -> usize {
    chain(id).last().unwrap()
}
/// Inner and outer radius of a ring.
fn band(t: &ArcanixTheme, depth: usize) -> (f32, f32) {
    if depth == 0 {
        return (t.n("menu.inner"), t.n("menu.radius"));
    }
    let inner = t.n("menu.radius")
        + t.n("menu.ring_gap")
        + (depth - 1) as f32 * (t.n("menu.ring") + t.n("menu.ring_gap"));
    (inner, inner + t.n("menu.ring"))
}
fn mid(t: &ArcanixTheme, depth: usize) -> f32 {
    let (i, o) = band(t, depth);
    (i + o) / 2.
}
/// Angle between neighbours in a ring; outer rings keep the same arc length.
fn step(t: &ArcanixTheme, depth: usize) -> f32 {
    if depth == 0 {
        FRAC_PI_4
    } else {
        t.n("menu.arc") / mid(t, depth)
    }
}
/// Shrinks the wheel to its canvas when the window is too narrow for every ring.
fn fit(b: Rectangle, t: &ArcanixTheme) -> f32 {
    (b.width.min(b.height) / 2. / (band(t, 2).1 + t.n("menu.pop"))).min(1.)
}
/// Centre angle, clockwise from the top. Children fan out around their parent.
fn angle(t: &ArcanixTheme, id: usize) -> f32 {
    let n = &nodes()[id];
    let Some(p) = n.parent else {
        return id as f32 * FRAC_PI_4;
    };
    let kids = &nodes()[p].kids;
    let j = kids.iter().position(|&k| k == id).unwrap() as f32;
    angle(t, p) + (j - (kids.len() - 1) as f32 / 2.) * step(t, n.depth)
}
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
    /// Keyboard focus, a first-level item.
    focus: usize,
    open: Tween,
    pop: Vec<Tween>,
    selection: Vec<Tween>,
    /// How far each node's own ring is unfolded.
    ring: Vec<Tween>,
}
impl Default for Wheel {
    fn default() -> Self {
        let n = nodes().len();
        Self {
            hover: None,
            pressed: None,
            selected: 0,
            focus: 0,
            open: Tween::settled(1.),
            pop: vec![Tween::settled(0.); n],
            selection: (0..n)
                .map(|i| Tween::settled(if i == 0 { 1. } else { 0. }))
                .collect(),
            ring: (0..n)
                .map(|i| Tween::settled(if i == 0 { 1. } else { 0. }))
                .collect(),
        }
    }
}
impl Wheel {
    /// Whose branch is unfolded: the hovered item, or the selection at rest.
    fn active(&self) -> usize {
        self.hover.unwrap_or(self.selected)
    }
    /// Gaps between sectors and rings are only visual: every angle belongs to its
    /// nearest sector, and a ring band reaches out to the next one. Past the arc
    /// of an unfolded ring the cursor falls through to the ring inside it, so the
    /// hover never drops out or jumps while the cursor sweeps around.
    fn hit(&self, p: Point, b: Rectangle, t: &ArcanixTheme) -> Option<usize> {
        let x = p.x - b.center_x();
        let y = p.y - b.center_y();
        let r = x.hypot(y) / fit(b, t);
        let pop = t.n("menu.pop");
        if r < t.n("menu.inner") - 7. {
            return None;
        }
        let a = x.atan2(-y);
        let mut depth = (0..3).find(|&d| r <= band(t, d).1 + pop)?;
        while depth > 0 {
            let open = (0..nodes().len())
                .find(|&i| nodes()[i].depth == depth - 1 && self.ring[i].to == 1.);
            if let Some(parent) = open {
                let kids = &nodes()[parent].kids;
                let off = (a - angle(t, parent) + PI).rem_euclid(TAU) - PI;
                let j = (off / step(t, depth) + (kids.len() - 1) as f32 / 2.).round();
                if (0. ..kids.len() as f32).contains(&j) {
                    return Some(kids[j as usize]);
                }
            }
            depth -= 1
        }
        let a = (a + FRAC_PI_4 / 2.).rem_euclid(TAU);
        Some((a / FRAC_PI_4) as usize % 8)
    }
    pub fn running(&self, n: Instant) -> bool {
        self.open.running(n)
            || self
                .pop
                .iter()
                .chain(&self.selection)
                .chain(&self.ring)
                .any(|x| x.running(n))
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
                    if on { "enter" } else { "exit" }, // i18n-ignore: Internal identifier or build setting.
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
                    self.focus = root(i)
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
        let was: Vec<f32> = self.ring.iter().map(|r| r.to).collect();
        let active: Vec<usize> = chain(self.active()).collect();
        let chosen: Vec<usize> = chain(self.selected).collect();
        for i in 0..nodes().len() {
            let on = |b: bool| if b { 1. } else { 0. };
            self.pop[i].target(on(self.hover == Some(i)), now, t, "base", false);
            self.selection[i].target(on(chosen.contains(&i)), now, t, "base", false);
            let unfold = active.contains(&i) && !nodes()[i].kids.is_empty();
            self.ring[i].target(
                on(unfold),
                now,
                t,
                if unfold { "enter" } else { "exit" }, // i18n-ignore: Internal identifier or build setting.
                true,
            )
        }
        // Rings of one level share their band, so a new ring waits for the one it
        // replaces to fold away instead of unfolding on top of it.
        let opened: Vec<usize> = (0..nodes().len())
            .filter(|&i| self.ring[i].to == 1. && was[i] == 0.)
            .collect();
        for i in opened {
            let wait = (0..nodes().len())
                .filter(|&j| j != i && nodes()[j].depth == nodes()[i].depth)
                .map(|j| self.ring[j].remaining(now))
                .max()
                .unwrap_or_default();
            self.ring[i].delay(wait)
        }
    }
    pub fn view<'a>(&'a self, t: &ArcanixTheme, l: &'a Localiser) -> El<'a> {
        self.scaled_view(t, 1., l)
    }
    pub fn scaled_view<'a>(&'a self, t: &ArcanixTheme, scale: f32, l: &'a Localiser) -> El<'a> {
        let canvas = canvas::Canvas::new(Drawing(self, t.clone(), l))
            .width(Fill)
            .height(scale * (2. * (band(t, 2).1 + t.n("menu.pop")) + 8.));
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
                    "open", // i18n-ignore: Internal identifier or build setting.
                    t.text("strong", l.t("menu-open", &[])),
                    Glow,
                    Some(Msg::Menu(Action::Open(true)))
                ),
                press(
                    t,
                    "hide", // i18n-ignore: Internal identifier or build setting.
                    t.text("strong", l.t("menu-close", &[])),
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
/// Children spread over this share of the unfold, the middle ones first.
const FAN_STAGGER: f32 = 0.25;
/// How much of the selection tint the open branch's children take.
const BRANCH_TINT: f32 = 0.35;
/// Ease out with a slight overshoot, for the fan.
fn out_back(x: f32) -> f32 {
    1. + 2.2 * (x - 1.).powi(3) + 1.2 * (x - 1.).powi(2)
}
/// A sector in frame space.
#[derive(Clone, Copy)]
struct Geo {
    theta: f32,
    half: f32,
    inner: f32,
    outer: f32,
    alpha: f32,
    color: iced::Color,
}
/// Ring segment with rounded corners of radius `d`.
fn sector(
    point: &impl Fn(f32, f32) -> Point,
    theta: f32,
    half: f32,
    inner: f32,
    outer: f32,
    d: f32,
) -> Path {
    let d = d.min((outer - inner) / 2.).max(0.);
    Path::new(|p| {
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
    })
}
struct Drawing<'a>(&'a Wheel, ArcanixTheme, &'a Localiser);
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
        let h = c.position().and_then(|p| self.0.hit(p, b, &self.1));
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
        let scale = fit(b, t)
            * if reduced() || w.open.to == 0. {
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
        let text = |f: &mut Frame, p: Point, s: &str, role: &str, c: iced::Color| {
            f.fill_text(canvas::Text {
                content: self.2.t(s, &[]),
                position: p,
                align_x: iced::alignment::Horizontal::Center.into(),
                align_y: iced::alignment::Vertical::Center,
                color: c,
                font: t.font(role),
                size: (t.n(&format!("font.{role}.size")) * scale).into(),
                ..Default::default()
            })
        };
        let corner = t.n("menu.corner");
        // Same visual gap everywhere: the first ring's gap, measured at its middle.
        let gap = t.n("menu.gap").to_radians() * mid(t, 0);
        let active: Vec<usize> = chain(w.active()).collect();
        // Where every visible sector is this frame.
        let geo: Vec<Option<Geo>> = nodes()
            .iter()
            .enumerate()
            .map(|(i, node)| {
                let unfold = node.parent.map_or(1., |p| w.ring[p].value(now));
                if unfold <= 0. {
                    return None;
                }
                let mut theta = angle(t, i);
                let mut fade = 1.;
                let mut shift = if reduced() {
                    0.
                } else {
                    w.pop[i].value(now) * t.n("menu.pop")
                };
                if let Some(p) = node.parent {
                    // Children fan out from under their parent, the middle ones
                    // first, with a slight overshoot.
                    let kids = &nodes()[p].kids;
                    let c = (kids.len() - 1) as f32 / 2.;
                    let j = kids.iter().position(|&k| k == i).unwrap() as f32;
                    let late = (j - c).abs() / c.max(1.) * FAN_STAGGER;
                    let u = ((unfold - late) / (1. - FAN_STAGGER)).clamp(0., 1.);
                    fade = (u * 1.6).min(1.);
                    if !reduced() {
                        let pa = angle(t, p);
                        theta = pa + (theta - pa) * out_back(u);
                        shift -= (1. - u) * t.n("motion.shift");
                    }
                }
                let (inner, outer) = band(t, node.depth);
                // The open branch's children take some of the selection tint.
                let branch = node
                    .parent
                    .filter(|p| active.contains(p))
                    .map_or(0., |p| BRANCH_TINT * w.ring[p].value(now));
                let color = if w.pressed == Some(i) {
                    t.c("menu.pressed")
                } else {
                    mix(
                        mix(t.c("menu.sector"), t.c("menu.hover"), w.pop[i].value(now)),
                        t.c("menu.selected"),
                        w.selection[i].value(now).max(branch),
                    )
                };
                Some(Geo {
                    theta,
                    half: (step(t, node.depth) - gap / mid(t, node.depth)) / 2.,
                    inner: inner + shift,
                    outer: outer + shift,
                    alpha: a * fade,
                    color,
                })
            })
            .collect();
        // Links under the sectors: a tab from each open parent to its ring and
        // bridges between neighbours, the colour running from one sector into the
        // other. They meet the sectors edge to edge on the same radial lines and
        // arcs: overlapping would double the translucent fill into a bright seam.
        let link = |f: &mut Frame,
                    path: &Path,
                    (p0, c0): (Point, iced::Color),
                    (p1, c1): (Point, iced::Color)| {
            f.fill(
                path,
                canvas::gradient::Linear::new(p0, p1)
                    .add_stop(0., c0)
                    .add_stop(1., c1),
            )
        };
        let arc = |b: &mut canvas::path::Builder, r: f32, from: f32, to: f32| {
            for j in 1..=12 {
                b.line_to(point(from + (to - from) * j as f32 / 12., r))
            }
        };
        for (i, node) in nodes().iter().enumerate() {
            let Some(p) = geo[i] else { continue };
            let kids: Vec<usize> = node
                .kids
                .iter()
                .copied()
                .filter(|&k| geo[k].is_some())
                .collect();
            if kids.is_empty() {
                continue;
            }
            let width = t.n(if node.depth == 0 {
                "menu.link"
            } else {
                "menu.link_deep"
            });
            // Odd: one straight tab to the middle child. Even: a fork, two tabs side
            // by side at the parent's middle bending out to the two middle children.
            // Both stay on the parent's flat outer edge.
            let n = kids.len();
            let mids = &kids[(n - 1) / 2..=n / 2];
            let r0 = p.outer;
            let flat = (p.half - corner / p.outer).max(0.);
            let w0 = (width / 2. / r0).min(flat / mids.len() as f32);
            for (m, &k) in mids.iter().enumerate() {
                let c = geo[k].unwrap();
                let r1 = c.inner;
                if r1 <= r0 {
                    continue;
                }
                let start = match (mids.len(), m) {
                    (1, _) => c.theta.clamp(p.theta - flat + w0, p.theta + flat - w0),
                    (_, 0) => p.theta - w0,
                    _ => p.theta + w0,
                };
                let (w1, mr) = (width / 2. / r1, (r0 + r1) / 2.);
                let path = Path::new(|b| {
                    b.move_to(point(start - w0, r0));
                    b.bezier_curve_to(
                        point(start - w0, mr),
                        point(c.theta - w1, mr),
                        point(c.theta - w1, r1),
                    );
                    arc(b, r1, c.theta - w1, c.theta + w1);
                    b.bezier_curve_to(
                        point(c.theta + w1, mr),
                        point(start + w0, mr),
                        point(start + w0, r0),
                    );
                    arc(b, r0, start + w0, start - w0);
                    b.close()
                });
                link(
                    &mut f,
                    &path,
                    (
                        point(start, p.outer),
                        p.color.scale_alpha(c.alpha.min(p.alpha)),
                    ),
                    (point(c.theta, c.inner), c.color.scale_alpha(c.alpha)),
                )
            }
            for pair in kids.windows(2) {
                let (x, y) = (geo[pair[0]].unwrap(), geo[pair[1]].unwrap());
                let r = (x.inner + x.outer + y.inner + y.outer) / 4.;
                let (l, h) = (x.theta + x.half, y.theta - y.half);
                if h <= l {
                    continue;
                }
                let alpha = x.alpha.min(y.alpha);
                link(
                    &mut f,
                    &sector(
                        &point,
                        (l + h) / 2.,
                        (h - l) / 2.,
                        r - width / 2.,
                        r + width / 2.,
                        0.,
                    ),
                    (point(x.theta + x.half, r), x.color.scale_alpha(alpha)),
                    (point(y.theta - y.half, r), y.color.scale_alpha(alpha)),
                )
            }
        }
        for (i, node) in nodes().iter().enumerate() {
            let Some(g) = geo[i] else { continue };
            let path = sector(&point, g.theta, g.half, g.inner, g.outer, corner);
            f.fill(&path, g.color.scale_alpha(g.alpha));
            if i == w.focus && w.focus != root(w.selected) {
                f.stroke(
                    &path,
                    Stroke::default()
                        .with_width(2.)
                        .with_color(t.c("accent").scale_alpha(g.alpha)),
                )
            }
            let fg = t.c(if w.selected == i {
                "accent"
            } else {
                "text.primary"
            });
            let at = point(g.theta, (g.inner + g.outer) / 2.);
            if node.depth == 0 {
                icon(&mut f, at, i, fg)
            } else {
                text(&mut f, at, node.label, "caption", fg.scale_alpha(g.alpha))
            }
        }
        let hub = Path::circle(center, (t.n("menu.inner") - 7.) * scale);
        f.fill(&hub, t.c("menu.hub").scale_alpha(a));
        f.stroke(
            &hub,
            Stroke::default().with_color(t.c("line").scale_alpha(a)),
        );
        let i = w.hover.unwrap_or(if w.focus != root(w.selected) {
            w.focus
        } else {
            w.selected
        });
        icon(&mut f, point(0., 26.), root(i), t.c("accent"));
        let at = |y: f32| Point::new(center.x, center.y + y * scale);
        text(
            &mut f,
            at(4.),
            nodes()[i].label,
            "strong",
            t.c("text.primary").scale_alpha(a),
        );
        text(
            &mut f,
            at(24.),
            if i == w.selected {
                "menu-selected"
            } else {
                "menu-enter-to-select"
            },
            "caption",
            t.c("text.secondary").scale_alpha(a),
        );
        vec![f.into_geometry()]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn label(i: Option<usize>) -> Option<&'static str> {
        i.map(|i| nodes()[i].label)
    }
    #[test]
    fn hit_regions() {
        let t = ArcanixTheme::default();
        let w = Wheel::default();
        let b = Rectangle::new(Point::ORIGIN, iced::Size::new(800., 800.));
        let at = |x, y| w.hit(Point::new(x, y), b, &t);
        assert_eq!(at(400., 400.), None);
        assert_eq!(at(400., 270.), Some(0));
        assert_eq!(at(530., 400.), Some(2));
        // in the visual gap between sectors 0 and 1, and between hub and ring
        assert_eq!(at(449., 280.), Some(0));
        assert_eq!(at(451., 280.), Some(1));
        assert_eq!(at(400., 400. - 78.), Some(0));
        // just past the outer edge, where a hovered sector pops out to
        assert_eq!(at(400., 400. - 179.), Some(0));
        // the selected item's ring is unfolded at rest
        assert_eq!(label(at(400., 185.)), Some("menu-countdown"));
        assert_eq!(at(400., 40.), None);
    }
    #[test]
    fn nested_rings() {
        let t = ArcanixTheme::default();
        let mut w = Wheel::default();
        let b = Rectangle::new(Point::ORIGIN, iced::Size::new(800., 800.));
        let east = |w: &Wheel, r: f32| w.hit(Point::new(400. + r, 400.), b, &t);
        let (two, three) = (mid(&t, 1), mid(&t, 2));
        // a folded ring's band falls through to the sector beneath it
        assert_eq!(label(east(&w, two)), Some("menu-music"));
        w.update(Action::Hover(Some(2)), &t);
        let lists = east(&w, two);
        assert_eq!(label(lists), Some("menu-playlists"));
        assert_eq!(label(east(&w, three)), Some("menu-playlists"));
        w.update(Action::Hover(lists), &t);
        assert_eq!(label(east(&w, three)), Some("menu-recent"));
        // Музыка stays unfolded under its open child; outside both arcs the
        // cursor lands on the first ring
        assert_eq!(w.ring[2].to, 1.);
        assert_eq!(w.hit(Point::new(400., 400. - three), b, &t), Some(0));
        // selecting a leaf keeps its branch open once the cursor leaves
        w.update(Action::Press(lists), &t);
        w.update(Action::Release(lists), &t);
        w.update(Action::Hover(None), &t);
        assert_eq!((w.ring[2].to, w.ring[0].to, w.focus), (1., 0., 2));
    }
    #[test]
    fn rings_do_not_overlap() {
        let t = ArcanixTheme::default();
        let mut w = Wheel::default();
        w.update(Action::Hover(Some(4)), &t);
        let now = Instant::now();
        let exit = t.duration("exit");
        assert!(w.ring[0].value(now + exit / 2) > 0.);
        assert_eq!(w.ring[4].value(now + exit / 2), 0.);
        assert_eq!(w.ring[4].value(now + exit + t.duration("enter")), 1.);
        // coming straight back does not wait for a ring that never showed
        w.update(Action::Hover(Some(0)), &t);
        assert!(w.ring[0].value(Instant::now()) > 0.);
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
