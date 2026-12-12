mod appearance;
mod controls;
mod examples;
mod motion;
use iced::{
    Center, Element,
    Length::{Fill, FillPortion},
    Subscription, Task,
    keyboard::{self, Key, key::Named},
    widget::{
        Space, column, container, mouse_area, operation, progress_bar, row, scrollable, text_input,
    },
    window,
};
use orbit_settings::{
    glass::{self, Finish},
    theme::{ButtonClass::*, Surface::*, widget::*, *},
};
use serde_json::{Value, json};
use std::time::Instant;
mod focus;
mod menu;
type El<'a> = Element<'a, Msg, ArcanixTheme>;
const PAGES: [&str; 5] = [
    "Основы",
    "Элементы",
    "Круговое меню",
    "Примеры экранов",
    "Анимации",
];
#[derive(Debug, Clone)]
enum Msg {
    #[cfg(feature = "theme-diagnostics")]
    Capture(window::Screenshot),
    Open(window::Id),
    Applied(u64, bool),
    Drag,
    Close,
    Min,
    Nav(usize),
    Set(String, Value),
    Reset,
    Hex(usize, String),
    Submit(usize),
    Tab(bool),
    Focus(focus::Target),
    Key(Named),
    Pointer,
    Input(String),
    Choose(usize),
    Toggle,
    Check,
    Slide(f32),
    Dialog,
    Agree,
    Cancel,
    Confirm,
    Popup,
    Frame(Instant),
    Menu(menu::Action),
    Noop,
}
struct Gallery {
    #[cfg(feature = "theme-diagnostics")]
    capture: Option<(usize, Instant)>,
    theme: ArcanixTheme,
    win: Option<window::Id>,
    generation: u64,
    page: usize,
    hex: [String; 2],
    keyboard: Option<iced::widget::Id>,
    input: String,
    choice: usize,
    toggle: bool,
    check: bool,
    slide: f32,
    dialog: Option<bool>,
    popup: Tween,
    menu: menu::Wheel,
}
impl Default for Gallery {
    fn default() -> Self {
        let theme = ArcanixTheme::default();
        #[cfg(feature = "theme-diagnostics")]
        let capture = std::env::args()
            .any(|a| a == "--diagnose-theme")
            .then(|| (0, Instant::now()));
        #[cfg(feature = "theme-diagnostics")]
        let theme = if capture.is_some() {
            diagnostic_theme()
        } else {
            theme
        };
        let accent = theme.value("accent").as_str().unwrap().to_string();
        Self {
            theme,
            win: None,
            #[cfg(feature = "theme-diagnostics")]
            capture,
            generation: 0,
            page: 0,
            hex: [accent.clone(), accent],
            keyboard: None,
            input: String::new(),
            choice: 1,
            toggle: true,
            check: false,
            slide: 65.,
            dialog: None,
            popup: Tween::settled(0.),
            menu: Default::default(),
        }
    }
}
fn main() -> iced::Result {
    #[cfg(all(windows, feature = "gpu"))]
    // SAFETY: this is the first action of single-threaded main, before iced starts workers.
    unsafe {
        std::env::set_var("WGPU_DX12_PRESENTATION_SYSTEM", "Visual")
    };
    let _ = reduced();
    iced::application(Gallery::default, Gallery::update, Gallery::view)
        .title("Arcanix · Витрина")
        .theme(|g: &Gallery| g.active_theme())
        .font(FONTS[0])
        .font(FONTS[1])
        .default_font(ArcanixTheme::default().font("body"))
        .subscription(Gallery::subscription)
        .window(window::Settings {
            size: if cfg!(feature = "theme-diagnostics") && std::env::args().any(|a| a == "--small")
            {
                iced::Size::new(1100., 700.)
            } else {
                iced::Size::new(1280., 800.)
            },
            min_size: Some(iced::Size::new(1100., 700.)),
            decorations: false,
            transparent: !cfg!(windows),
            ..Default::default()
        })
        .run()
}
impl Gallery {
    fn active_theme(&self) -> ArcanixTheme {
        if self.dialog.is_some() {
            self.theme.dialog_theme()
        } else {
            self.theme.clone()
        }
    }
    fn subscription(&self) -> Subscription<Msg> {
        let mut subs = vec![
            window::open_events().map(Msg::Open),
            iced::event::listen_with(|e, status, _| match e {
                iced::Event::Mouse(iced::mouse::Event::ButtonPressed(_)) => Some(Msg::Pointer),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Tab),
                    modifiers,
                    ..
                }) => Some(Msg::Tab(modifiers.shift())),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Named(Named::Escape),
                    ..
                }) => Some(Msg::Key(Named::Escape)),
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: Key::Character(c),
                    ..
                }) if status == iced::event::Status::Ignored => match c.as_str() {
                    "1" | "2" | "3" => Some(Msg::Set(
                        "material".into(),
                        json!(["acrylic", "mica", "solid"][c.parse::<usize>().unwrap() - 1]),
                    )),
                    _ => None,
                },
                _ => None,
            }),
        ];
        let now = Instant::now();
        #[cfg(feature = "theme-diagnostics")]
        let auto = self.capture.is_some();
        #[cfg(not(feature = "theme-diagnostics"))]
        let auto = false;
        if auto || self.popup.running(now) || self.menu.running(now) {
            subs.push(window::frames().map(Msg::Frame))
        }
        Subscription::batch(subs)
    }
    fn apply(&mut self) -> Task<Msg> {
        self.generation += 1;
        let gen_id = self.generation;
        let Some(id) = self.win else {
            return Task::none();
        };
        let f = match self.theme.value("material").as_str() {
            Some("mica") => Finish::Mica,
            Some("acrylic") => Finish::Acrylic,
            _ => Finish::Solid,
        };
        glass::apply(id, f).map(move |ok| Msg::Applied(gen_id, ok))
    }
    fn update(&mut self, m: Msg) -> Task<Msg> {
        #[cfg(feature = "theme-diagnostics")]
        if let Some((i, start)) = self.capture {
            if let Msg::Capture(ref shot) = m {
                let name = format!(
                    "target/gallery-{i}-{}x{}.rgba",
                    shot.size.width, shot.size.height
                );
                std::fs::write(&name, &shot.rgba).unwrap();
                eprintln!(
                    "{name} {} {:?}",
                    iced::theme::Base::name(&self.active_theme()),
                    diagnostics()
                );
                if i == 5 {
                    assert_eq!(
                        self.active_theme().c("level.critical"),
                        ArcanixTheme::default().c("level.critical")
                    );
                    self.dialog = None;
                    let _ = self.update(Msg::Reset);
                    for _ in 0..100 {
                        self.menu.update(menu::Action::Open(false), &self.theme);
                        self.menu.update(menu::Action::Open(true), &self.theme);
                        for event in [Msg::Popup, Msg::Popup, Msg::Dialog, Msg::Cancel] {
                            let _ = self.update(event);
                            let _ = self.view();
                        }
                    }
                    assert_eq!(diagnostics(), [1; 4]);
                    return iced::exit();
                }
                self.page = (i + 1).min(4);
                if i == 3 {
                    self.popup = Tween::settled(1.)
                }
                if i == 4 {
                    self.dialog = Some(false)
                }
                self.capture = Some((i + 1, Instant::now()));
                return Task::none();
            }
            if matches!(m, Msg::Frame(_)) && start.elapsed().as_millis() > 450 {
                if let Some(id) = self.win {
                    self.capture = Some((i, Instant::now() + std::time::Duration::from_secs(60)));
                    return window::screenshot(id).map(Msg::Capture);
                }
            }
        }
        if self.dialog.is_some()
            && !matches!(
                m,
                Msg::Agree
                    | Msg::Confirm
                    | Msg::Cancel
                    | Msg::Key(_)
                    | Msg::Tab(_)
                    | Msg::Focus(_)
                    | Msg::Pointer
                    | Msg::Applied(..)
                    | Msg::Frame(_)
            )
        {
            return Task::none();
        }
        match m {
            Msg::Open(id) => {
                self.win = Some(id);
                return self.apply();
            }
            Msg::Applied(g, ok) if g == self.generation => self.theme.set_dwm_ok(ok),
            Msg::Nav(i) => self.page = i,
            Msg::Pointer => self.keyboard = None,
            Msg::Tab(reverse) => {
                return iced::advanced::widget::operate(focus::Scan::new(reverse)).map(Msg::Focus);
            }
            Msg::Focus(target) => {
                self.keyboard = Some(target.id.clone());
                return target.task();
            }
            Msg::Dialog => {
                self.keyboard = None;
                self.dialog = Some(false);
                return operation::focus("cancel");
            }
            Msg::Agree => self.dialog = self.dialog.map(|x| !x),
            Msg::Confirm if self.dialog != Some(true) => {}
            Msg::Confirm | Msg::Cancel | Msg::Key(Named::Escape) if self.dialog.is_some() => {
                self.dialog = None;
                return operation::focus("show");
            }
            Msg::Drag => {
                if let Some(w) = self.win {
                    return window::drag(w);
                }
            }
            Msg::Min => {
                if let Some(w) = self.win {
                    return window::minimize(w, true);
                }
            }
            Msg::Close | Msg::Key(Named::Escape) => return iced::exit(),
            Msg::Set(k, v) => {
                if self.theme.set(&k, v).is_ok() {
                    if k == "material" {
                        return self.apply();
                    }
                    if k == "accent" {
                        self.hex
                            .fill(self.theme.value("accent").as_str().unwrap().to_owned())
                    }
                }
            }
            Msg::Hex(i, s) => self.hex[i] = s,
            Msg::Submit(i) => {
                let s = self.hex[i].to_uppercase();
                if s.len() == 7 && hex(&s).is_some() {
                    return self.update(Msg::Set("accent".into(), json!(s)));
                }
            }
            Msg::Reset => {
                self.theme = Default::default();
                self.hex
                    .fill(self.theme.value("accent").as_str().unwrap().into());
                return self.apply();
            }
            Msg::Input(x) => self.input = x,
            Msg::Toggle => self.toggle = !self.toggle,
            Msg::Check => self.check = !self.check,
            Msg::Slide(v) => self.slide = v,
            Msg::Choose(i) => self.choice = i,
            Msg::Menu(a) => self.menu.update(a, &self.theme),
            Msg::Popup => {
                let open = self.popup.to == 0.;
                self.popup.target(
                    if open { 1. } else { 0. },
                    Instant::now(),
                    &self.theme,
                    if open { "enter" } else { "exit" },
                    true,
                )
            }
            Msg::Frame(now) => {
                let _ = now;
            }
            _ => {}
        }
        Task::none()
    }
    fn view(&self) -> El<'_> {
        if let Some(agreed) = self.dialog {
            return iced::widget::stack![
                layer(self.page_view(), &self.theme, true),
                self.dialog_view(agreed)
            ]
            .into();
        }
        iced::widget::stack![layer(self.page_view(), &self.theme, false)].into()
    }
    fn page_view(&self) -> El<'_> {
        let t = &self.theme;
        let title = mouse_area(
            container(
                row![
                    t.icon(Icon::Menu, 24., t.c("accent")),
                    t.text("strong", "Arcanix  ·  Витрина")
                ]
                .spacing(12)
                .align_y(Center),
            )
            .width(Fill)
            .height(42)
            .align_y(Center),
        )
        .on_press(Msg::Drag);
        let header = row![
            title,
            press(
                t,
                "min",
                t.icon(Icon::Minimize, 18., t.c("text.primary")),
                Ghost,
                Some(Msg::Min)
            ),
            press(
                t,
                "close",
                t.icon(Icon::Close, 18., t.c("text.primary")),
                Ghost,
                Some(Msg::Close)
            )
        ]
        .align_y(Center);
        let mut nav = column![].width(204).spacing(6);
        for (i, label) in PAGES.iter().enumerate() {
            nav = nav.push(press(
                t,
                format!("nav{i}"),
                row![
                    t.icon(
                        Icon::ALL[13 + i],
                        18.,
                        t.c(if self.page == i {
                            "accent"
                        } else {
                            "text.secondary"
                        })
                    ),
                    t.text("body", *label)
                ]
                .spacing(10)
                .align_y(Center)
                .width(Fill),
                Row(self.page == i),
                Some(Msg::Nav(i)),
            ))
        }
        let section = match self.page {
            0 => self.foundations(),
            1 => self.controls(),
            2 => self.menu.view(t),
            3 => self.examples(),
            _ => self.motion(),
        };
        let center = scrollable(
            column![
                t.text("display", PAGES[self.page]),
                section,
                Space::new().height(22)
            ]
            .spacing(20)
            .padding(10),
        )
        .width(Fill)
        .height(Fill)
        .id(format!("section{}", self.page));
        container(
            column![
                header,
                row![
                    nav,
                    center,
                    scrollable(self.panel(0))
                        .id("sidebar")
                        .width(350)
                        .height(Fill)
                ]
                .spacing(18)
            ]
            .spacing(16),
        )
        .padding(t.n("space.pad"))
        .width(Fill)
        .height(Fill)
        .into()
    }
}
#[cfg(test)]
mod tests;
