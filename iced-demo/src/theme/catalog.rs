use super::*;
use iced::{
    Border, Font, Shadow, Vector,
    widget::{button, container, progress_bar, scrollable, svg, text, text_input},
};
pub const FONTS: [&[u8]; 4] = [
    include_bytes!("../../assets/fonts/MedeoSans-Light.ttf"),
    include_bytes!("../../assets/fonts/MedeoSans-Regular.ttf"),
    include_bytes!("../../assets/fonts/MedeoSans-Medium.ttf"),
    include_bytes!("../../assets/fonts/MedeoSans-SemiBold.ttf"),
];
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Icon {
    Timer,
    Cloud,
    Music,
    Folder,
    Settings,
    Power,
    Search,
    Calendar,
    Check,
    Minimize,
    Close,
    Refresh,
    ChevronRight,
    Palette,
    Controls,
    Menu,
    Window,
    Play,
    Warning,
    Activity,
}
impl Icon {
    pub const ALL: [Self; 20] = [
        Self::Timer,
        Self::Cloud,
        Self::Music,
        Self::Folder,
        Self::Settings,
        Self::Power,
        Self::Search,
        Self::Calendar,
        Self::Check,
        Self::Minimize,
        Self::Close,
        Self::Refresh,
        Self::ChevronRight,
        Self::Palette,
        Self::Controls,
        Self::Menu,
        Self::Window,
        Self::Play,
        Self::Warning,
        Self::Activity,
    ];
}
pub const ICONS: [&str; 20] = [
    include_str!("../../assets/lucide/timer.svg"),
    include_str!("../../assets/lucide/cloud.svg"),
    include_str!("../../assets/lucide/music.svg"),
    include_str!("../../assets/lucide/folder.svg"),
    include_str!("../../assets/lucide/sliders-horizontal.svg"),
    include_str!("../../assets/lucide/power.svg"),
    include_str!("../../assets/lucide/search.svg"),
    include_str!("../../assets/lucide/calendar.svg"),
    include_str!("../../assets/lucide/check.svg"),
    include_str!("../../assets/lucide/minus.svg"),
    include_str!("../../assets/lucide/x.svg"),
    include_str!("../../assets/lucide/refresh-cw.svg"),
    include_str!("../../assets/lucide/chevron-right.svg"),
    include_str!("../../assets/lucide/palette.svg"),
    include_str!("../../assets/lucide/toggle-left.svg"),
    include_str!("../../assets/lucide/circle-dot.svg"),
    include_str!("../../assets/lucide/app-window.svg"),
    include_str!("../../assets/lucide/play.svg"),
    include_str!("../../assets/lucide/triangle-alert.svg"),
    include_str!("../../assets/lucide/activity.svg"),
];
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ButtonClass {
    /// Accent fill.
    Primary,
    /// Accent fill with a glow, for the one action that should stand out.
    Glow,
    Secondary,
    Ghost,
    Row(bool),
    Segment(bool),
    Swatch(Color, bool),
}
#[derive(Clone, Copy, Debug)]
pub enum Surface {
    InputRing(bool),
    Plain,
    Card,
    Panel,
    Dialog,
    Scrim,
    Tile(Color),
    /// A colour washing in from one side at the given angle (radians) and
    /// fading out by the middle; stack several for a soft backdrop.
    Wash(f32, Color),
    /// A card faded as a whole (fill and border) for enter/exit animations.
    Fade(f32),
    Track,
}
pub fn border(c: Color, w: f32, r: f32) -> Border {
    Border::default().color(c).width(w).rounded(r)
}
/// Blends in premultiplied alpha, so fading to or from a transparent colour
/// keeps the visible hue instead of passing through dark grey.
pub fn mix(x: Color, y: Color, t: f32) -> Color {
    let f = |a: f32, b: f32| a + (b - a) * t;
    let a = f(x.a, y.a);
    if a <= 0. {
        return Color::TRANSPARENT;
    }
    let p = |cx: f32, cy: f32| f(cx * x.a, cy * y.a) / a;
    Color::from_rgba(p(x.r, y.r), p(x.g, y.g), p(x.b, y.b), a)
}
impl iced::theme::Base for ArcanixTheme {
    fn default(_: iced::theme::Mode) -> Self {
        Default::default()
    }
    fn mode(&self) -> iced::theme::Mode {
        if self.light() {
            iced::theme::Mode::Light
        } else {
            iced::theme::Mode::Dark
        }
    }
    fn base(&self) -> iced::theme::Style {
        iced::theme::Style {
            background_color: self.backdrop(),
            text_color: self.c("text.primary"),
        }
    }
    fn palette(&self) -> Option<iced::theme::Palette> {
        None
    }
    fn name(&self) -> &str {
        &self.name
    }
}
impl ArcanixTheme {
    pub fn font(&self, role: &str) -> Font {
        Font {
            weight: match self.n(&format!("font.{role}.weight")) as u16 {
                300 => iced::font::Weight::Light,
                500 => iced::font::Weight::Medium,
                600 => iced::font::Weight::Semibold,
                _ => iced::font::Weight::Normal,
            },
            ..Font::with_name(
                self.assets
                    .loaded_fonts
                    .families
                    .get(role)
                    .copied()
                    .unwrap_or(self.family),
            )
        }
    }
    pub fn text<'a>(&self, role: &str, s: impl text::IntoFragment<'a>) -> text::Text<'a, Self> {
        let role = if role == "value" { "strong" } else { role };
        text::Text::new(s)
            .font(self.font(role))
            .size(self.n(&format!("font.{role}.size")))
            .class((role == "caption").then(|| self.c("text.secondary")))
            .wrapping(text::Wrapping::None)
    }
    pub fn handle(&self, i: Icon) -> svg::Handle {
        self.icons[i as usize].clone()
    }
    pub fn icon(&self, i: Icon, size: f32, c: Color) -> svg::Svg<'static, Self> {
        svg::Svg::new(self.handle(i))
            .width(size)
            .height(size)
            .class(Color { a: 1., ..c })
            .opacity(c.a)
    }
}
pub(super) fn icons(stroke: f32, overrides: &[(Icon, Vec<u8>)]) -> Arc<Vec<svg::Handle>> {
    static ICONS_DEFAULT: OnceLock<Arc<Vec<svg::Handle>>> = OnceLock::new();
    if !overrides.is_empty() {
        let mut v = build_icons(stroke);
        for (i, data) in overrides {
            Arc::make_mut(&mut v)[*i as usize] = svg::Handle::from_memory(data.clone())
        }
        return v;
    }
    if stroke == 1.6 {
        ICONS_DEFAULT.get_or_init(|| build_icons(stroke)).clone()
    } else {
        build_icons(stroke)
    }
}
fn build_icons(stroke: f32) -> Arc<Vec<svg::Handle>> {
    count(1);
    Arc::new(
        ICONS
            .iter()
            .map(|s| {
                svg::Handle::from_memory(
                    s.replace("stroke-width=\"2\"", &format!("stroke-width=\"{stroke}\""))
                        .into_bytes(),
                )
            })
            .collect(),
    )
}
impl text::Catalog for ArcanixTheme {
    type Class<'a> = Option<Color>;
    fn default<'a>() -> Self::Class<'a> {
        None
    }
    fn style(&self, c: &Self::Class<'_>) -> text::Style {
        text::Style { color: *c }
    }
}
impl svg::Catalog for ArcanixTheme {
    type Class<'a> = Color;
    fn default<'a>() -> Self::Class<'a> {
        Color::WHITE
    }
    fn style(&self, c: &Color, _: svg::Status) -> svg::Style {
        svg::Style { color: Some(*c) }
    }
}
impl container::Catalog for ArcanixTheme {
    type Class<'a> = Surface;
    fn default<'a>() -> Self::Class<'a> {
        Surface::Plain
    }
    fn style(&self, k: &Surface) -> container::Style {
        let mut s = container::Style::default();
        let c = match k {
            Surface::Plain => return s,
            Surface::InputRing(on) => {
                if *on {
                    s.border = border(self.c("accent"), 2., self.n("radius.control") + 2.)
                }
                return s;
            }
            Surface::Tile(c) => *c,
            Surface::Wash(angle, c) => {
                s.background = Some(
                    iced::gradient::Linear::new(*angle)
                        .add_stop(0., *c)
                        .add_stop(0.6, c.scale_alpha(0.))
                        .into(),
                );
                return s;
            }
            Surface::Fade(a) => {
                let mut s = self.style(&Surface::Card);
                if let Some(iced::Background::Color(c)) = s.background {
                    s.background = Some(c.scale_alpha(*a).into());
                }
                s.border.color = s.border.color.scale_alpha(*a);
                return s;
            }
            Surface::Card if self.file.backgrounds.contains_key("card") => Color::TRANSPARENT,
            Surface::Track => self.c("controls.segment_track"),
            Surface::Scrim => self.c("window.shadow"),
            Surface::Dialog => self.c("window.solid"),
            _ => self.c("surface.card"),
        };
        let panel = matches!(k, Surface::Panel | Surface::Dialog);
        if !matches!(k, Surface::Scrim) {
            s.border = border(
                self.c("line"),
                1.,
                self.n(if panel {
                    "radius.window"
                } else {
                    "radius.control"
                }),
            )
        }
        if panel {
            s.shadow = Shadow {
                color: self.c("window.shadow"),
                offset: Vector::new(0., self.n("window.shadow_y")),
                blur_radius: self.n("window.shadow_blur"),
            }
        }
        s.background = Some(c.into());
        s
    }
}
impl progress_bar::Catalog for ArcanixTheme {
    type Class<'a> = &'static str;
    fn default<'a>() -> Self::Class<'a> {
        "accent"
    }
    fn style(&self, c: &&str) -> progress_bar::Style {
        progress_bar::Style {
            background: self.c("controls.track").into(),
            bar: self.c(c).into(),
            border: Border::default().rounded(999),
        }
    }
}
impl button::Catalog for ArcanixTheme {
    type Class<'a> = ButtonClass;
    fn default<'a>() -> Self::Class<'a> {
        ButtonClass::Secondary
    }
    fn style(&self, k: &ButtonClass, status: button::Status) -> button::Style {
        use ButtonClass::*;
        let mut s = button::Style {
            border: Border::default().rounded(self.n("radius.button")),
            text_color: self.c("text.primary"),
            ..Default::default()
        };
        let h = status == button::Status::Hovered;
        let p = status == button::Status::Pressed;
        let d = status == button::Status::Disabled;
        let mut bg = match *k {
            Primary | Glow | Segment(true) => {
                let mut a = self.c("accent");
                if h {
                    a = mix(a, Color::WHITE, self.n("interaction.light"))
                }
                if p {
                    a = mix(a, Color::BLACK, self.n("interaction.dark"))
                }
                s.text_color = on_accent(a);
                if *k == Glow && !p && !d {
                    s.shadow = Shadow {
                        color: self.c(if h { "glow.hover" } else { "glow" }),
                        offset: Vector::ZERO,
                        blur_radius: self.n(if h { "glow.hover_blur" } else { "glow.blur" }),
                    }
                }
                a
            }
            Swatch(c, on) => {
                s.border = border(s.text_color, if on { 2. } else { 0. }, 999.);
                s.text_color = on_accent(c);
                c
            }
            Secondary => {
                s.border = s.border.color(self.c("line")).width(1);
                self.c(if p {
                    "controls.pressed"
                } else if h {
                    "surface.control-hover"
                } else {
                    "surface.control"
                })
            }
            Row(on) => {
                if p {
                    self.c("selection.pressed")
                } else if on {
                    self.c("selection")
                } else if h {
                    self.c("surface.row-hover")
                } else {
                    Color::TRANSPARENT
                }
            }
            Ghost | Segment(false) => {
                if *k != Ghost {
                    s.text_color = self.c("text.secondary")
                }
                if p {
                    self.c("controls.ghost")
                } else if h {
                    self.c("surface.control")
                } else {
                    Color::TRANSPARENT
                }
            }
        };
        if d {
            let a = self.n("interaction.disabled");
            bg.a *= a;
            s.text_color.a *= a;
            s.border.color.a *= a
        }
        s.background = Some(bg.into());
        s
    }
}
impl text_input::Catalog for ArcanixTheme {
    type Class<'a> = bool;
    fn default<'a>() -> Self::Class<'a> {
        false
    }
    fn style(&self, keyboard: &bool, status: text_input::Status) -> text_input::Style {
        let focus = *keyboard && matches!(status, text_input::Status::Focused { .. });
        text_input::Style {
            background: self.c("surface.control").into(),
            border: border(
                self.c(if focus { "accent" } else { "line" }),
                if focus { 2. } else { 1. },
                self.n("radius.control"),
            ),
            icon: self.c("text.secondary"),
            placeholder: self.c("text.secondary"),
            value: self.c("text.primary"),
            selection: self.c("selection"),
        }
    }
}
impl scrollable::Catalog for ArcanixTheme {
    type Class<'a> = ();
    fn default<'a>() -> Self::Class<'a> {}
    fn style(&self, _: &(), _: scrollable::Status) -> scrollable::Style {
        let rail = scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                background: self.c("line").into(),
                border: Border::default().rounded(999),
            },
        };
        scrollable::Style {
            container: Default::default(),
            vertical_rail: rail,
            horizontal_rail: rail,
            gap: None,
            auto_scroll: scrollable::AutoScroll {
                background: self.c("window.solid").into(),
                border: Default::default(),
                shadow: Default::default(),
                icon: self.c("text.primary"),
            },
        }
    }
}
