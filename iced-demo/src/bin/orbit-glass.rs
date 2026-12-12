#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use iced::{
    Color, Element, Fill, Font, Point, Rectangle, Renderer, Size, Task, Theme, alignment, mouse,
    widget::{button, canvas, column, container, mouse_area, row, slider, space, text},
    window,
};
use std::f32::consts::{FRAC_PI_2, TAU};
const WHITE: Color = Color::from_rgb8(247, 249, 255);
const SOFT: Color = Color::from_rgb8(189, 197, 214);
const INK: Color = Color::from_rgb8(12, 15, 25);
const COLORS: [Color; 4] = [
    Color::from_rgb8(167, 237, 221),
    Color::from_rgb8(189, 177, 255),
    Color::from_rgb8(255, 184, 147),
    Color::from_rgb8(143, 205, 255),
];
const ICON: Font = Font::with_name("Segoe MDL2 Assets");
const ITEMS: [(&str, &str); 8] = [
    ("\u{e823}", "Таймер"),
    ("\u{e753}", "Погода"),
    ("\u{e8d6}", "Музыка"),
    ("\u{e8da}", "Файлы"),
    ("\u{e713}", "Настройки"),
    ("\u{e7e8}", "Питание"),
    ("\u{e721}", "Поиск"),
    ("\u{e787}", "Календарь"),
];
fn fade(c: Color, a: f32) -> Color {
    Color { a, ..c }
}
/// Default transparency per material: mica gets a denser veil to hide the wallpaper tint.
fn preset(f: Finish) -> u8 {
    if f == Finish::Mica { 45 } else { 55 }
}
#[derive(Debug, Clone, Copy, PartialEq)]
enum Finish {
    Acrylic,
    Mica,
    Solid,
}
#[derive(Clone, Debug)]
enum Msg {
    Open(window::Id),
    Effect(Finish),
    Applied(bool),
    Tint(usize),
    Clear(u8),
    Opacity(u8),
    Radius(u16),
    Gap(u8),
    Select(usize),
    Reset,
    Drag,
    Min,
    Close,
}
struct Glass {
    win: Option<window::Id>,
    finish: Finish,
    ok: bool,
    tint: usize,
    clear: [u8; 2], // independent acrylic and mica levels
    opacity: u8,    // extra darkening on top, %
    radius: u16,
    gap: u8,
    selected: usize,
}
impl Default for Glass {
    fn default() -> Self {
        Self {
            win: None,
            finish: Finish::Acrylic,
            ok: false,
            tint: 0,
            clear: [preset(Finish::Acrylic), preset(Finish::Mica)],
            opacity: 0,
            radius: 178,
            gap: 5,
            selected: 0,
        }
    }
}

#[cfg(windows)]
fn apply(id: window::Id, finish: Finish) -> Task<Msg> {
    use raw_window_handle::RawWindowHandle;
    #[repr(C)]
    struct Margins(i32, i32, i32, i32);
    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attr: u32, value: *const i32, size: u32) -> i32;
        fn DwmExtendFrameIntoClientArea(hwnd: isize, margins: *const Margins) -> i32;
    }
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetWindowLongW(hwnd: isize, index: i32) -> i32;
        fn SetWindowLongW(hwnd: isize, index: i32, value: i32) -> i32;
        fn SetWindowPos(
            hwnd: isize,
            after: isize,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            flags: u32,
        ) -> i32;
    }
    window::run(id, move |w| {
        let Ok(handle) = w.window_handle() else {
            return false;
        };
        let RawWindowHandle::Win32(win) = handle.as_raw() else {
            return false;
        };
        let hwnd = win.hwnd.get();
        let material = match finish {
            Finish::Acrylic => 3,
            Finish::Mica => 2,
            Finish::Solid => 1,
        };
        // SAFETY: the live HWND belongs to this window. DWM copies the four-byte
        // attributes and MARGINS during the synchronous calls.
        unsafe {
            // Avoid a second caption drawn by DWM behind the custom header.
            const GWL_STYLE: i32 = -16;
            const WS_CAPTION: i32 = 0x00c00000;
            let style = GetWindowLongW(hwnd, GWL_STYLE);
            if style & WS_CAPTION != 0 {
                SetWindowLongW(hwnd, GWL_STYLE, style & !WS_CAPTION);
                SetWindowPos(hwnd, 0, 0, 0, 0, 0, 0x37); // FRAMECHANGED without moving or activating
            }
            DwmSetWindowAttribute(hwnd, 20, &1, 4);
            DwmSetWindowAttribute(hwnd, 33, &2, 4);
            let frame = DwmExtendFrameIntoClientArea(hwnd, &Margins(-1, -1, -1, -1));
            let result = DwmSetWindowAttribute(hwnd, 38, &material, 4);
            frame >= 0 && result >= 0
        }
    })
    .map(Msg::Applied)
}
#[cfg(not(windows))]
fn apply(_: window::Id, _: Finish) -> Task<Msg> {
    Task::done(Msg::Applied(false))
}
fn pill(c: Color, selected: bool) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, s| {
        let hover = matches!(s, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: Some(
                if selected {
                    c
                } else {
                    fade(WHITE, if hover { 0.16 } else { 0.055 })
                }
                .into(),
            ),
            text_color: if selected { INK } else { WHITE },
            border: iced::border::rounded(20),
            ..Default::default()
        }
    }
}
fn track(c: Color) -> impl Fn(&Theme, slider::Status) -> slider::Style {
    move |theme, s| {
        let mut t = slider::default(theme, s).with_circular_handle(7);
        t.rail.backgrounds = (c.into(), fade(WHITE, 0.14).into());
        t.rail.width = 4.;
        t.handle.background = WHITE.into();
        t.handle.border_width = 0.;
        t
    }
}
impl Glass {
    fn material_index(&self) -> Option<usize> {
        match self.finish {
            Finish::Acrylic => Some(0),
            Finish::Mica => Some(1),
            Finish::Solid => None,
        }
    }
    fn backdrop(&self) -> Color {
        let share = self
            .material_index()
            .filter(|_| self.ok)
            .map_or(0.0, |i| self.clear[i] as f32 / 100.);
        let dim = 1. - self.opacity as f32 / 100.;
        let alpha = 1. - share * dim;
        let level = 0.105 * (1. - share) * dim;
        Color::from_rgba(level, level, level * 1.04, alpha)
    }
    fn update(&mut self, m: Msg) -> Task<Msg> {
        match m {
            Msg::Open(id) => {
                self.win = Some(id);
                return apply(id, self.finish);
            }
            Msg::Effect(e) => {
                self.finish = e;
                if let Some(id) = self.win {
                    return apply(id, e);
                }
            }
            Msg::Applied(ok) => self.ok = ok,
            Msg::Select(n) => self.selected = n,
            Msg::Radius(r) => self.radius = r,
            Msg::Gap(g) => self.gap = g,
            Msg::Clear(v) => {
                if let Some(i) = self.material_index() {
                    self.clear[i] = v;
                }
            }
            Msg::Opacity(o) => self.opacity = o,
            Msg::Tint(i) => self.tint = i,
            Msg::Reset => {
                *self = Self {
                    win: self.win,
                    ..Self::default()
                };
                if let Some(id) = self.win {
                    return apply(id, self.finish);
                }
            }
            Msg::Drag => {
                if let Some(id) = self.win {
                    return window::drag(id);
                }
            }
            Msg::Min => {
                if let Some(id) = self.win {
                    return window::minimize(id, true);
                }
            }
            Msg::Close => return iced::exit(),
        }
        Task::none()
    }
    fn view(&self) -> Element<'_, Msg> {
        let c = COLORS[self.tint];
        let top = mouse_area(
            container(
                row![
                    text("◉").size(21).color(c),
                    text("O R B I T").size(14),
                    text("  /  ").color(SOFT),
                    text("Студия меню").size(14).color(SOFT)
                ]
                .align_y(iced::Center)
                .spacing(8),
            )
            .width(Fill)
            .padding([12, 22]),
        )
        .on_press(Msg::Drag);
        let sys = |glyph: &'static str, m| {
            button(text(glyph).font(ICON).size(12))
                .on_press(m)
                .padding([12, 16])
                .style(button::text)
        };
        let head =
            row![top, sys("\u{e921}", Msg::Min), sys("\u{e8bb}", Msg::Close)].align_y(iced::Center);
        let choice = |s: &'static str, e| {
            button(text(s).size(14))
                .on_press(Msg::Effect(e))
                .padding([9, 15])
                .style(pill(c, e == self.finish))
        };
        let mut swatches = row![].spacing(12);
        for (i, col) in COLORS.iter().copied().enumerate() {
            swatches = swatches.push(
                button(
                    container(
                        text(if self.tint == i { "\u{e73e}" } else { "" })
                            .size(14)
                            .font(ICON),
                    )
                    .center(32),
                )
                .padding(0)
                .style(pill(col, true))
                .on_press(Msg::Tint(i)),
            );
        }
        let label = |s: &'static str, val: String| {
            row![
                text(s).size(15),
                space::horizontal(),
                text(val).color(c).size(15)
            ]
        };
        let panel = column![
            text("Оформление")
                .font(Font::with_name("Segoe UI Semibold"))
                .size(28),
            column![
                text("Материал окна").size(14).color(SOFT),
                row![
                    choice("Акрил", Finish::Acrylic),
                    choice("Слюда", Finish::Mica),
                    choice("Сплошной", Finish::Solid)
                ]
                .spacing(6)
            ]
            .spacing(10),
            column![text("Цвет акцента").size(14).color(SOFT), swatches].spacing(10),
            if let Some(i) = self.material_index().filter(|_| self.ok) {
                column![
                    label("Видимость фона", format!("{} %", self.clear[i])),
                    slider(0..=100, self.clear[i], Msg::Clear).style(track(c))
                ]
                .spacing(9)
            } else {
                column![
                    text("Фон непрозрачный").size(14).color(SOFT),
                    space::vertical().height(16)
                ]
                .spacing(9)
            },
            column![
                label("Затемнение", format!("{} %", self.opacity)),
                slider(0..=95, self.opacity, Msg::Opacity).style(track(c))
            ]
            .spacing(9),
            column![
                label("Радиус меню", format!("{} px", self.radius)),
                slider(132..=194, self.radius, Msg::Radius).style(track(c))
            ]
            .spacing(9),
            column![
                label("Зазор", format!("{}°", self.gap)),
                slider(2..=14, self.gap, Msg::Gap).style(track(c))
            ]
            .spacing(9),
            button(text("Сбросить настройки").size(14))
                .padding([10, 18])
                .on_press(Msg::Reset)
                .style(pill(c, false))
        ]
        .spacing(22);
        let right = container(panel).padding(25).width(340).style(|_| {
            container::Style::default()
                .background(fade(INK, 0.70))
                .border(iced::border::rounded(24).color(fade(WHITE, 0.08)).width(1))
        });
        let hint = if !self.ok && self.finish != Finish::Solid {
            "Эффект недоступен. Используется сплошной фон."
        } else {
            "Наведите на сектор и нажмите, чтобы закрепить выбор."
        };
        let stage = column![
            canvas(self).width(Fill).height(438),
            text(hint).size(14).color(SOFT)
        ]
        .spacing(8)
        .align_x(iced::Center);
        let body = row![stage, right].align_y(iced::Center).spacing(16);
        column![head, container(body).padding([12, 24]).center_y(Fill)].into()
    }
}
#[derive(Default)]
struct Wheel {
    hover: std::cell::Cell<Option<usize>>,
    cache: canvas::Cache,
    key: std::cell::Cell<Option<(usize, u16, u8, usize)>>,
}
impl Glass {
    fn hit(&self, b: Rectangle, cur: mouse::Cursor) -> Option<usize> {
        let v = cur.position_over(b)? - b.center();
        let d = v.x.hypot(v.y);
        if !(82.0..=self.radius as f32).contains(&d) {
            return None;
        }
        let step = TAU / 8.;
        let phase = (v.y.atan2(v.x) + FRAC_PI_2 + step / 2.).rem_euclid(TAU);
        let margin = (self.gap as f32).to_radians() / 2.;
        let local = phase % step;
        (local >= margin && local <= step - margin).then_some((phase / step) as usize % 8)
    }
}
impl canvas::Program<Msg> for Glass {
    type State = Wheel;
    fn update(
        &self,
        s: &mut Wheel,
        e: &canvas::Event,
        b: Rectangle,
        cur: mouse::Cursor,
    ) -> Option<canvas::Action<Msg>> {
        match e {
            canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => self
                .hit(b, cur)
                .map(|i| canvas::Action::publish(Msg::Select(i)).and_capture()),
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. } | mouse::Event::CursorLeft) => {
                let next = self.hit(b, cur);
                (s.hover.replace(next) != next).then(canvas::Action::request_redraw)
            }
            _ => None,
        }
    }
    fn draw(
        &self,
        state: &Wheel,
        renderer: &Renderer,
        _: &Theme,
        b: Rectangle,
        cur: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let active = self.hit(b, cur).unwrap_or(self.selected);
        let key = Some((active, self.radius, self.gap, self.tint));
        if state.key.replace(key) != key {
            state.cache.clear()
        }
        vec![state.cache.draw(renderer, b.size(), |f| {
            let o = f.center();
            let c = COLORS[self.tint];
            let r = self.radius as f32;
            let at = |a: f32, d: f32| Point::new(o.x + d * a.cos(), o.y + d * a.sin());
            let label = |s: &str, pos: Point, color: Color, size: f32, font: Font| canvas::Text {
                content: s.to_string(),
                position: pos,
                color,
                size: size.into(),
                font,
                align_x: iced::widget::text::Alignment::Center,
                align_y: alignment::Vertical::Center,
                ..Default::default()
            };
            for k in 0..64 {
                let a = k as f32 * TAU / 64.;
                let tick = canvas::Path::line(
                    at(a, r + 12.),
                    at(a, r + if k % 8 == 0 { 20. } else { 15. }),
                );
                f.stroke(
                    &tick,
                    canvas::Stroke::default()
                        .with_width(1.3)
                        .with_color(if k % 8 == 0 { c } else { fade(WHITE, 0.28) }),
                );
            }
            for (i, (symbol, _)) in ITEMS.iter().enumerate() {
                let a = i as f32 * TAU / 8. - FRAC_PI_2;
                let on = i == active;
                let half = TAU / 16. - (self.gap as f32).to_radians() / 2.;
                let l = a - half;
                let h = a + half;
                let outer = r + if on { 6. } else { 0. };
                let inner = 82.;
                let round = 9.;
                let path = canvas::Path::new(|p| {
                    p.move_to(at(l, inner + round));
                    p.line_to(at(l, outer - round));
                    p.quadratic_curve_to(at(l, outer), at(l + round / outer, outer));
                    for j in 1..=16 {
                        p.line_to(at(
                            l + round / outer + (h - l - 2. * round / outer) * j as f32 / 16.,
                            outer,
                        ));
                    }
                    p.quadratic_curve_to(at(h, outer), at(h, outer - round));
                    p.line_to(at(h, inner + round));
                    p.quadratic_curve_to(at(h, inner), at(h - round / inner, inner));
                    for j in 1..=12 {
                        p.line_to(at(
                            h - round / inner - (h - l - 2. * round / inner) * j as f32 / 12.,
                            inner,
                        ));
                    }
                    p.quadratic_curve_to(at(l, inner), at(l, inner + round));
                    p.close();
                });
                f.fill(&path, if on { c } else { fade(INK, 0.68) });
                f.stroke(
                    &path,
                    canvas::Stroke::default().with_color(fade(WHITE, 0.10)),
                );
                f.fill_text(label(
                    symbol,
                    at(a, (r + inner) * 0.5),
                    if on { INK } else { WHITE },
                    25.,
                    ICON,
                ));
            }
            let center = canvas::Path::circle(o, 72.);
            f.fill(&center, fade(INK, 0.82));
            f.stroke(&center, canvas::Stroke::default().with_color(fade(c, 0.4)));
            f.fill_text(label(
                ITEMS[active].0,
                Point::new(o.x, o.y - 16.),
                c,
                30.,
                ICON,
            ));
            f.fill_text(label(
                ITEMS[active].1,
                Point::new(o.x, o.y + 21.),
                WHITE,
                16.,
                Font::with_name("Segoe UI Semibold"),
            ));
        })]
    }
}
fn main() -> iced::Result {
    // Set before Iced starts its worker threads. This only affects this process.
    #[cfg(windows)]
    unsafe {
        std::env::set_var("WGPU_DX12_PRESENTATION_SYSTEM", "Visual")
    };
    iced::application(Glass::default, Glass::update, Glass::view)
        .title("Orbit Glass")
        .theme(|_: &Glass| Theme::Dark)
        .subscription(|_| {
            iced::Subscription::batch([
                window::open_events().map(Msg::Open),
                iced::event::listen_with(|event, _, _| {
                    use iced::keyboard::{Event, Key, key::Named};
                    match event {
                        iced::Event::Keyboard(Event::KeyPressed {
                            key: Key::Character(key),
                            ..
                        }) => match key.as_str() {
                            "1" => Some(Msg::Effect(Finish::Acrylic)),
                            "2" => Some(Msg::Effect(Finish::Mica)),
                            "3" => Some(Msg::Effect(Finish::Solid)),
                            _ => None,
                        },
                        iced::Event::Keyboard(Event::KeyPressed {
                            key: Key::Named(Named::Escape),
                            ..
                        }) => Some(Msg::Close),
                        _ => None,
                    }
                }),
            ])
        })
        .default_font(Font::with_name("Segoe UI"))
        .style(|s: &Glass, _| iced::theme::Style {
            background_color: s.backdrop(),
            text_color: WHITE,
        })
        .window(window::Settings {
            size: Size::new(940., 680.),
            position: window::Position::Centered,
            decorations: false,
            resizable: false,
            // DirectComposition handles alpha. Keep the underlying HWND hit-testable.
            transparent: !cfg!(windows),
            ..Default::default()
        })
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn independent_material_levels() {
        let mut g = Glass {
            ok: true,
            ..Glass::default()
        };
        let acrylic = g.backdrop();
        let _ = g.update(Msg::Clear(72));
        let _ = g.update(Msg::Effect(Finish::Mica));
        assert!(g.backdrop().a > acrylic.a);
        let _ = g.update(Msg::Effect(Finish::Acrylic));
        assert!((g.backdrop().a - 0.28).abs() < 0.001);
        let _ = g.update(Msg::Clear(100));
        assert_eq!(g.backdrop(), Color::TRANSPARENT);
        g.ok = false;
        assert_eq!(g.backdrop().a, 1.);
    }
    #[test]
    fn wheel_hit_regions() {
        let app = Glass::default();
        let b = Rectangle::new(Point::ORIGIN, Size::new(440., 440.));
        let at = |x, y| app.hit(b, mouse::Cursor::Available(Point::new(x, y)));
        assert_eq!(at(220., 220.), None);
        assert_eq!(at(220., 90.), Some(0));
        assert_eq!(at(350., 220.), Some(2));
        assert_eq!(at(220., 5.), None);
        assert_eq!(at(270., 100.), None);
    }
}
