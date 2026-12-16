#[cfg(not(test))]
use orbit_settings::settings_store;
#[cfg(test)]
mod settings_store {
    use orbit_settings::{settings_store as store, theme::Diagnostic};
    thread_local! {pub static ROOT:tempfile::TempDir=tempfile::tempdir().unwrap();}
    pub fn config_root() -> Option<std::path::PathBuf> {
        Some(ROOT.with(|r| r.path().to_owned()))
    }
    pub fn load_language() -> String {
        store::load_at(&config_root().unwrap())
    }
    pub fn save_language(t: &str) -> Result<(), Diagnostic> {
        store::save_at(&config_root().unwrap(), t)
    }
}
fn gallery_dir() -> Option<std::path::PathBuf> {
    Some(settings_store::config_root()?.join("themes"))
}
use orbit_settings::i18n::{Arg, Localiser, PackSet};
mod appearance;
mod controls;
mod debug;
mod examples;
mod limits_panel;
mod motion;
#[cfg(test)]
mod spike_keyed;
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
mod editor;
use orbit_settings::theme::gallery::*;
#[derive(Debug, Clone)]
enum Msg {
    Language(String),
    Edit(editor::Action),
    FontReady(u64, bool),
    #[cfg(feature = "theme-diagnostics")]
    Capture(window::Screenshot),
    Open(window::Id),
    Applied(u64, bool),
    Drag,
    Resize(window::Direction),
    Maximize,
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
    Frame,
    Meter(debug::Reading),
    Stress,
    Info(Box<iced::system::Information>),
    Scale(f32),
    Resized(iced::Size),
    Menu(menu::Action),
    Limits(limits_panel::Action),
    Noop,
}
struct Gallery {
    i18n: Localiser,
    language: String,
    warning: Option<Diagnostic>,
    library: Library,
    editor: editor::State,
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
    /// Popup target waiting for the first frame: starting the tween on click would
    /// spend the curve's fast opening before frames flow, which reads as a jump.
    popup_next: Option<f32>,
    menu: menu::Wheel,
    limits: limits_panel::State,
    /// One timestamp per update, shared by `view` and `subscription`, so the frame
    /// that renders a finished animation is also the one that stops the frame clock.
    clock: Instant,
    debug: debug::Stats,
}
impl Default for Gallery {
    fn default() -> Self {
        let (library, mut errors) = Library::scan(&gallery_dir().into_iter().collect::<Vec<_>>());
        let id = std::env::args()
            .skip_while(|s| s != "--theme")
            .nth(1)
            .unwrap_or_else(|| "arcanix".into());
        let loaded = library.load(&id);
        errors.extend(loaded.errors.clone());
        let language = settings_store::load_language();
        let i18n = Self::localise(&language);
        let language = i18n
            .choices
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(&language.replace('_', "-")))
            .map(|(k, _)| k.clone())
            .unwrap_or_else(|| "system".into());
        for e in &errors {
            eprintln!("{}", i18n.diag(e))
        }
        let theme = ArcanixTheme::from_loaded(&loaded, Default::default()).unwrap();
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
            language,
            warning: None,
            editor: editor::State::new(&theme, errors, i18n.t("editor-new-name", &[])),
            i18n,
            library,
            theme,
            win: None,
            #[cfg(feature = "theme-diagnostics")]
            capture,
            generation: 0,
            page: if loaded.errors.is_empty() {
                0
            } else {
                PAGE_EDITOR
            },
            hex: [accent.clone(), accent],
            keyboard: None,
            input: String::new(),
            choice: 1,
            toggle: true,
            check: false,
            slide: 65.,
            dialog: None,
            popup: Tween::settled(0.),
            popup_next: None,
            menu: Default::default(),
            limits: Default::default(),
            clock: Instant::now(),
            debug: Default::default(),
        }
    }
}
fn main() -> iced::Result {
    #[cfg(all(windows, feature = "gpu"))]
    // SAFETY: this is the first action of single-threaded main, before iced starts workers.
    unsafe {
        std::env::set_var("WGPU_DX12_PRESENTATION_SYSTEM", "Visual"); // i18n-ignore: Internal identifier or build setting.
        // With Vulkan compiled in, wgpu's default order picks it over DX12. Keep
        // DX12 the default; WGPU_BACKEND=vulkan still opts in.
        if std::env::var_os("WGPU_BACKEND").is_none() {
            std::env::set_var("WGPU_BACKEND", "dx12")
        }
    };
    let _ = reduced();
    let initial = Gallery::default();
    let fonts = initial.theme.assets.loaded_fonts.bytes.clone();
    let boot = std::cell::RefCell::new(Some(initial));
    let app = iced::application(
        move || boot.take().unwrap_or_default(),
        Gallery::update,
        Gallery::view,
    )
    .title(Gallery::title)
    .theme(|g: &Gallery| g.active_theme());
    let app = fonts.into_iter().fold(app, |app, f| app.font(f));
    FONTS
        .iter()
        .fold(app, |app, f| app.font(*f))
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
/// Invisible edge and corner strips: the window has no OS frame, so resizing goes
/// through `drag_resize`. The middle is empty space and lets input through.
fn grips<'a>() -> El<'a> {
    use iced::mouse::Interaction as I;
    use iced::widget::Space;
    use window::Direction as D;
    const EDGE: f32 = 6.;
    let grip = |w: iced::Length, h: iced::Length, d: D, i: I| -> El<'a> {
        mouse_area(Space::new().width(w).height(h))
            .on_press(Msg::Resize(d))
            .interaction(i)
            .into()
    };
    let e = iced::Length::Fixed(EDGE);
    iced::widget::column![
        row![
            grip(e, e, D::NorthWest, I::ResizingDiagonallyDown),
            grip(Fill, e, D::North, I::ResizingVertically),
            grip(e, e, D::NorthEast, I::ResizingDiagonallyUp),
        ],
        row![
            grip(e, Fill, D::West, I::ResizingHorizontally),
            Space::new().width(Fill).height(Fill),
            grip(e, Fill, D::East, I::ResizingHorizontally),
        ]
        .height(Fill),
        row![
            grip(e, e, D::SouthWest, I::ResizingDiagonallyUp),
            grip(Fill, e, D::South, I::ResizingVertically),
            grip(e, e, D::SouthEast, I::ResizingDiagonallyDown),
        ],
    ]
    .into()
}
impl Gallery {
    fn title(&self) -> String {
        self.tr("window-title")
    }
    fn localise(tag: &str) -> Localiser {
        Localiser::new(
            tag,
            &if cfg!(test) {
                vec!["en".into()]
            } else {
                sys_locale::get_locales().collect::<Vec<_>>()
            },
            &settings_store::config_root()
                .map(|r| PackSet::scan(&r.join("languages")))
                .unwrap_or_default(),
        )
    }
    fn switch_language(&mut self, tag: &str) {
        self.i18n = Self::localise(tag);
        self.language = tag.into()
    }
    fn tr(&self, id: &str) -> String {
        self.i18n.t(id, &[])
    }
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
        let now = self.clock;
        #[cfg(feature = "theme-diagnostics")]
        let auto = self.capture.is_some();
        #[cfg(not(feature = "theme-diagnostics"))]
        let auto = false;
        subs.push(window::resize_events().map(|(_, s)| Msg::Resized(s)));
        if auto
            || (self.page == PAGE_DEBUG && self.debug.stress)
            || self.popup_next.is_some()
            || self.popup.running(now)
            || self.menu.running(now)
        {
            subs.push(window::frames().map(|_| Msg::Frame))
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
        self.clock = Instant::now();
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
            if matches!(m, Msg::Frame) && start.elapsed().as_millis() > 450 {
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
                    | Msg::Frame
                    | Msg::Info(_)
                    | Msg::Meter(_)
                    | Msg::Scale(_)
                    | Msg::Resized(_)
            )
        {
            return Task::none();
        }
        match m {
            Msg::Language(tag) => {
                self.switch_language(&tag);
                self.warning = settings_store::save_language(&tag).err()
            }
            Msg::Edit(a) => return self.edit(a),
            Msg::Limits(a) => self.limits.update(a),
            Msg::FontReady(id, ok) => self.editor.ready(id, ok),
            Msg::Open(id) => {
                self.win = Some(id);
                return Task::batch([
                    self.apply(),
                    iced::system::information().map(|i| Msg::Info(Box::new(i))),
                    window::scale_factor(id).map(Msg::Scale),
                    window::size(id).map(Msg::Resized),
                ]);
            }
            Msg::Info(i) => self.debug.info = Some(*i),
            Msg::Scale(f) => self.debug.scale = f,
            Msg::Resized(s) => self.debug.size = s,
            Msg::Applied(g, ok) if g == self.generation => self.theme.set_dwm_ok(ok),
            Msg::Nav(i) => {
                self.page = i;
                if i == PAGE_DEBUG {
                    return iced::system::information().map(|i| Msg::Info(Box::new(i)));
                }
            }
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
                return operation::focus("cancel"); // i18n-ignore: Internal identifier or build setting.
            }
            Msg::Agree => self.dialog = self.dialog.map(|x| !x),
            Msg::Confirm if self.dialog != Some(true) => {}
            Msg::Confirm | Msg::Cancel | Msg::Key(Named::Escape) if self.dialog.is_some() => {
                self.dialog = None;
                return operation::focus("show"); // i18n-ignore: Internal identifier or build setting.
            }
            Msg::Drag => {
                if let Some(w) = self.win {
                    return window::drag(w);
                }
            }
            Msg::Resize(d) => {
                if let Some(w) = self.win {
                    return window::drag_resize(w, d);
                }
            }
            Msg::Maximize => {
                if let Some(w) = self.win {
                    return window::toggle_maximize(w);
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
                self.theme.reset_settings();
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
                let open = self.popup_next.unwrap_or(self.popup.to) == 0.;
                self.popup_next = Some(if open { 1. } else { 0. })
            }
            Msg::Meter(r) => self.debug.meter = r,
            Msg::Stress => self.debug.stress = !self.debug.stress,
            Msg::Frame => {
                if let Some(v) = self.popup_next.take() {
                    let kind = if v == 1. { "enter" } else { "exit" }; // i18n-ignore: Internal identifier or build setting.
                    self.popup.target(v, self.clock, &self.theme, kind, true)
                }
            }
            _ => {}
        }
        Task::none()
    }
    fn view(&self) -> El<'_> {
        let page = layer(
            backdrop(&self.theme, "window", self.page_view()),
            &self.theme,
            self.dialog.is_some(),
        );
        match self.dialog {
            Some(agreed) => iced::widget::stack![page, self.dialog_view(agreed), grips()],
            None => iced::widget::stack![page, grips()],
        }
        .into()
    }
    fn page_view(&self) -> El<'_> {
        let t = &self.theme;
        let title = mouse_area(
            container(
                row![
                    t.icon(Icon::Menu, 24., t.c("accent")),
                    t.text("strong", self.tr("window-title"))
                ]
                .spacing(12)
                .align_y(Center),
            )
            .width(Fill)
            .height(42)
            .align_y(Center),
        )
        .on_press(Msg::Drag)
        .on_double_click(Msg::Maximize);
        let header = row![
            title,
            iced::widget::tooltip(
                press(
                    t,
                    "min",
                    t.icon(Icon::Minimize, 18., t.c("text.primary")),
                    Ghost,
                    Some(Msg::Min)
                ),
                t.text("caption", self.tr("window-minimise")),
                iced::widget::tooltip::Position::Bottom
            ),
            iced::widget::tooltip(
                press(
                    t,
                    "close", // i18n-ignore: Internal identifier or build setting.
                    t.icon(Icon::Close, 18., t.c("text.primary")),
                    Ghost,
                    Some(Msg::Close)
                ),
                t.text("caption", self.tr("window-close")),
                iced::widget::tooltip::Position::Bottom
            )
        ]
        .align_y(Center);
        let mut nav = column![].width(NAV_WIDTH).spacing(6);
        for (i, (label, icon)) in PAGES.iter().enumerate() {
            nav = nav.push(press(
                t,
                format!("nav{i}"),
                row![
                    t.icon(
                        *icon,
                        18.,
                        t.c(if self.page == i {
                            "accent"
                        } else {
                            "text.secondary"
                        })
                    ),
                    t.text("body", self.tr(label))
                ]
                .spacing(10)
                .align_y(Center)
                .width(Fill),
                Row(self.page == i),
                Some(Msg::Nav(i)),
            ))
        }
        let section = match self.page {
            0 => self.foundations(t),
            1 => self.controls(t),
            2 => self.menu.view(t, &self.i18n),
            3 => self.examples(t),
            4 => self.motion(),
            PAGE_EDITOR => self.editor_view(),
            _ => self.debug(),
        };
        let center = scrollable(
            column![
                t.text("display", self.tr(PAGES[self.page].0)),
                section,
                Space::new().height(22)
            ]
            .spacing(20)
            .padding(CONTENT_PAD),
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
                    if self.page == PAGE_EDITOR {
                        El::from(Space::new().width(0))
                    } else {
                        El::from(
                            scrollable(self.panel(t, 0))
                                .id("sidebar")
                                .width(SIDEBAR_WIDTH)
                                .height(Fill),
                        )
                    }
                ]
                .spacing(GAP)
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
