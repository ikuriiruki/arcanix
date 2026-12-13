#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]
use iced::{
    Color, Element, Fill, Point, Rectangle, Renderer, Theme, alignment, border, mouse,
    widget::{button, canvas, checkbox, column, container, row, slider, space, text, text_input},
};
use orbit_settings::theme::{DiagKind, Diagnostic};
use serde::{Deserialize, Serialize};
use std::{
    f32::consts::{FRAC_PI_2, TAU},
    fs,
    io::Write,
    path::{Path, PathBuf},
};
type Result<T> = std::result::Result<T, Diagnostic>;
const DEFAULTS: &str = include_str!("../settings.json");
const MUTED: Color = Color::from_rgb8(175, 184, 199);

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
enum Accent {
    Mint,
    Iris,
    Peach,
}
impl Accent {
    fn color(self) -> Color {
        match self {
            Self::Mint => Color::from_rgb8(103, 231, 201),
            Self::Iris => Color::from_rgb8(181, 160, 255),
            Self::Peach => Color::from_rgb8(255, 176, 129),
        }
    }
}
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
struct Settings {
    name: String,
    sectors: u8,
    radius: u16,
    gap: u8,
    numbers: bool,
    accent: Accent,
    #[serde(flatten)]
    extra: serde_json::Map<String, serde_json::Value>,
}
impl Settings {
    fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty() || self.name.chars().count() > 26 {
            return Err(Diagnostic::new(DiagKind::MenuName));
        }
        if !(3..=12).contains(&self.sectors) || !(96..=160).contains(&self.radius) || self.gap > 12
        {
            return Err(Diagnostic::new(DiagKind::MenuRange));
        }
        Ok(())
    }
    fn parse(bytes: &[u8]) -> Result<Self> {
        let cfg: Self =
            serde_json::from_slice(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes))
                .map_err(|e| Diagnostic::new(DiagKind::Settings).detail(e))?;
        cfg.validate()?;
        Ok(cfg)
    }
}
fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(Diagnostic::new(DiagKind::ReadSettings).detail(e)),
    }
}
fn save(path: &Path, original: Option<&[u8]>, cfg: &Settings) -> Result<Vec<u8>> {
    cfg.validate()?;
    let mut data = serde_json::to_vec_pretty(cfg)
        .map_err(|e| Diagnostic::new(DiagKind::Settings).detail(e))?;
    data.push(b'\n');
    let mut tmp = tempfile::NamedTempFile::new_in(path.parent().unwrap())
        .map_err(|e| Diagnostic::new(DiagKind::Settings).detail(e))?;
    tmp.write_all(&data)
        .and_then(|_| tmp.as_file().sync_all())
        .map_err(|e| Diagnostic::new(DiagKind::Settings).detail(e))?;
    if read(path)?.as_deref() != original {
        return Err(Diagnostic::new(DiagKind::Conflict));
    }
    if original.is_some() {
        tmp.persist(path)
    } else {
        tmp.persist_noclobber(path)
    }
    .map_err(|e| Diagnostic::new(DiagKind::Settings).detail(e))?;
    Ok(data)
}
struct App {
    i18n: orbit_settings::i18n::Localiser,
    path: PathBuf,
    cfg: Settings,
    original: Option<Vec<u8>>,
    failure: Option<Diagnostic>,
    status: String,
    blocked: bool,
}
#[derive(Debug, Clone)]
enum Msg {
    Name(String),
    Sectors(u8),
    Radius(u16),
    Gap(u8),
    Numbers(bool),
    Accent(Accent),
    Save,
    Reload,
    Reset,
}
impl App {
    fn tr(&self, id: &str) -> String {
        self.i18n.t(id, &[])
    }
    fn boot() -> Self {
        let path = std::env::args_os()
            .nth(1)
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                std::env::current_exe()
                    .unwrap()
                    .with_file_name("settings.json")
            });
        let mut app = Self {
            i18n: orbit_settings::i18n::Localiser::new(
                &orbit_settings::settings_store::load_language(),
                &sys_locale::get_locales().collect::<Vec<_>>(),
                &orbit_settings::i18n::PackSet::installed(),
            ),
            path: std::path::absolute(path).unwrap(),
            cfg: Settings::parse(DEFAULTS.as_bytes()).unwrap(),
            original: None,
            failure: None,
            status: String::new(),
            blocked: true,
        };
        app.reload();
        app
    }
    fn reload(&mut self) {
        match read(&self.path).and_then(|raw| {
            let cfg = Settings::parse(raw.as_deref().unwrap_or(DEFAULTS.as_bytes()))?;
            Ok((raw, cfg))
        }) {
            Ok((raw, mut cfg)) => {
                if raw.is_none() {
                    cfg.name = self.tr("settings-my-menu")
                }
                self.status = if raw.is_some() {
                    self.tr("settings-loaded")
                } else {
                    self.tr("settings-new-file")
                }
                .into();
                self.cfg = cfg;
                self.original = raw;
                self.blocked = false;
            }
            Err(e) => {
                self.blocked = true;
                self.failure = Some(e);
            }
        }
    }
    fn update(&mut self, m: Msg) {
        self.failure = None;
        self.status = self.tr("settings-unsaved-changes").into();
        match m {
            Msg::Name(n) => self.cfg.name = n,
            Msg::Sectors(s) => self.cfg.sectors = s,
            Msg::Radius(r) => self.cfg.radius = r,
            Msg::Gap(g) => self.cfg.gap = g,
            Msg::Numbers(n) => self.cfg.numbers = n,
            Msg::Accent(c) => self.cfg.accent = c,
            Msg::Reload => self.reload(),
            Msg::Reset => {
                let mut defaults = Settings::parse(DEFAULTS.as_bytes()).unwrap();
                defaults.extra = std::mem::take(&mut self.cfg.extra);
                self.cfg = defaults;
            }
            Msg::Save if !self.blocked => {
                match save(&self.path, self.original.as_deref(), &self.cfg) {
                    Ok(data) => {
                        self.original = Some(data);
                        self.status = self.tr("settings-saved-to-json").into()
                    }
                    Err(e) => self.failure = Some(e),
                }
            }
            Msg::Save => {}
        }
    }
    fn view(&self) -> Element<'_, Msg> {
        let c = &self.cfg;
        let accent = c.accent.color();
        let heading = |title: String, value: String| {
            row![text(title), space::horizontal(), text(value).color(accent)]
        };
        let swatch = |a: Accent, title: String| {
            button(text(title).size(14).color(a.color()))
                .padding([8, 12])
                .style(if c.accent == a {
                    button::secondary
                } else {
                    button::text
                })
                .on_press(Msg::Accent(a))
        };
        let form = column![
            text(self.tr("settings-name")).color(MUTED),
            text_input(&self.tr("settings-my-menu"), &c.name)
                .on_input(Msg::Name)
                .padding(10),
            heading(self.tr("settings-sectors"), c.sectors.to_string()),
            slider(3..=12, c.sectors, Msg::Sectors),
            heading(
                self.tr("settings-radius"),
                self.i18n.number("settings-pixels", c.radius as f64, 0)
            ),
            slider(96..=160, c.radius, Msg::Radius),
            heading(self.tr("settings-gap"), format!("{}°", c.gap)),
            slider(0..=12, c.gap, Msg::Gap),
            checkbox(c.numbers)
                .label(self.tr("settings-show-numbers"))
                .on_toggle(Msg::Numbers),
            row![
                swatch(Accent::Mint, self.tr("settings-mint")),
                swatch(Accent::Iris, self.tr("settings-iris")),
                swatch(Accent::Peach, self.tr("settings-peach"))
            ]
            .spacing(5)
        ]
        .spacing(15)
        .width(300);
        let preview = container(
            column![
                canvas(self).width(Fill).height(340),
                text(c.name.chars().take(26).collect::<String>()).size(18)
            ]
            .spacing(4)
            .align_x(iced::Center),
        )
        .center_x(Fill)
        .padding(14)
        .style(|_| {
            container::Style::default()
                .background(Color::from_rgb8(21, 24, 32))
                .border(border::rounded(20))
        });
        let status = if self.blocked || c.validate().is_ok() {
            self.failure
                .as_ref()
                .map(|d| self.i18n.diag(d))
                .unwrap_or_else(|| self.status.clone())
        } else {
            self.i18n.diag(&c.validate().unwrap_err())
        };
        let actions = row![
            button(text(self.tr("settings-defaults")))
                .style(button::text)
                .on_press(Msg::Reset),
            button(text(self.tr("settings-reload")))
                .style(button::secondary)
                .on_press(Msg::Reload),
            space::horizontal(),
            button(text(self.tr("settings-save-json")))
                .padding([10, 20])
                .on_press_maybe((!self.blocked && c.validate().is_ok()).then_some(Msg::Save))
        ]
        .spacing(12)
        .align_y(iced::Center);
        container(iced::widget::scrollable(
            column![
                row![
                    text("ORBIT").size(17).color(accent),
                    text(self.tr("settings-radial-menu")).size(25)
                ]
                .spacing(16)
                .align_y(iced::Center),
                row![form, preview].spacing(32).align_y(iced::Center),
                text(self.path.display().to_string()).size(13).color(MUTED),
                text(status).size(15).color(accent),
                actions
            ]
            .spacing(14)
            .padding(26),
        ))
        .height(Fill)
        .into()
    }
}
#[derive(Default)]
struct Preview {
    hovered: std::cell::Cell<Option<u8>>,
    geometry: canvas::Cache,
    overlay: canvas::Cache,
    drawn: std::cell::Cell<Option<u8>>,
    key: std::cell::Cell<Option<(u8, u16, u8, bool, Accent)>>,
}
impl Settings {
    fn sector_at(&self, b: Rectangle, cursor: mouse::Cursor) -> Option<u8> {
        let v = cursor.position_over(b)? - b.center();
        let r = (self.radius as f32).min(b.width * 0.46);
        if !(r * 0.47..=r).contains(&v.x.hypot(v.y)) {
            return None;
        }
        let step = TAU / self.sectors as f32;
        let phase = (v.y.atan2(v.x) + FRAC_PI_2 + step * 0.5).rem_euclid(TAU);
        let offset = phase % step;
        let margin = (self.gap as f32).to_radians() * 0.5;
        (offset >= margin && offset <= step - margin).then_some((phase / step) as u8 % self.sectors)
    }
}
impl canvas::Program<Msg> for App {
    type State = Preview;
    fn update(
        &self,
        state: &mut Preview,
        event: &canvas::Event,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Msg>> {
        let active = match event {
            canvas::Event::Mouse(mouse::Event::CursorMoved { .. }) => self.cfg.sector_at(b, cursor),
            canvas::Event::Mouse(mouse::Event::CursorLeft) => None,
            _ => return None,
        };
        (state.hovered.replace(active) != active).then(canvas::Action::request_redraw)
    }
    fn draw(
        &self,
        state: &Preview,
        renderer: &Renderer,
        _: &Theme,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let c = &self.cfg;
        let active = c.sector_at(b, cursor);
        state.hovered.set(active);
        let key = Some((c.sectors, c.radius, c.gap, c.numbers, c.accent));
        if state.key.replace(key) != key {
            state.geometry.clear();
            state.overlay.clear();
        }
        if state.drawn.replace(active) != active {
            state.overlay.clear();
        }
        let draw_layer = |f: &mut canvas::Frame, overlay: bool| {
            let o = f.center();
            let c = &self.cfg;
            let r = (c.radius as f32).min(b.width * 0.46);
            let inner = r * 0.47;
            let step = TAU / c.sectors as f32;
            let at = |a: f32, d: f32| Point::new(o.x + a.cos() * d, o.y + a.sin() * d);
            let label = |s: String, pos: Point, color: Color, size: f32| canvas::Text {
                content: s,
                position: pos,
                color,
                size: size.into(),
                align_x: iced::widget::text::Alignment::Center,
                align_y: alignment::Vertical::Center,
                ..Default::default()
            };

            // Bound chord error to about 0.2 logical pixels at the largest radius.
            let segments = (step * 11.).ceil() as i32;
            let range = match (overlay, active) {
                (true, Some(i)) => i..i + 1,
                (true, None) => 0..0,
                (false, _) => 0..c.sectors,
            };
            for i in range {
                let angle = i as f32 * step - FRAC_PI_2;
                let half = (step - (c.gap as f32).to_radians()) * 0.5;
                let hover = overlay;
                let path = canvas::Path::new(|p| {
                    let a = |k: i32| angle - half + 2. * half * k as f32 / segments as f32;
                    p.move_to(at(a(0), inner));
                    for k in 0..=segments {
                        p.line_to(at(a(k), r + if hover { 5. } else { 0. }));
                    }
                    for k in (0..=segments).rev() {
                        p.line_to(at(a(k), inner));
                    }
                    p.close();
                });
                let col = c.accent.color();
                f.fill(&path, if hover { col } else { Color { a: 0.18, ..col } });
                let pos = at(angle, (inner + r) * 0.5);
                if c.numbers {
                    f.fill_text(label(
                        format!("{:02}", i + 1),
                        pos,
                        if hover { Color::BLACK } else { col },
                        17.,
                    ));
                } else {
                    f.fill(
                        &canvas::Path::circle(pos, 4.),
                        if hover { Color::BLACK } else { col },
                    );
                }
            }
            if overlay {
                f.fill_text(label(
                    active
                        .map(|i| format!("#{}", i + 1))
                        .unwrap_or_else(|| "ORBIT".into()),
                    o,
                    c.accent.color(),
                    19.,
                ));
            }
        };
        vec![
            state
                .geometry
                .draw(renderer, b.size(), |f| draw_layer(f, false)),
            state
                .overlay
                .draw(renderer, b.size(), |f| draw_layer(f, true)),
        ]
    }
}
// Optional renderer diagnostics for comparing local builds.
struct AdapterLog;
impl log::Log for AdapterLog {
    fn enabled(&self, meta: &log::Metadata<'_>) -> bool {
        meta.target().starts_with("iced_wgpu") && meta.level() <= log::Level::Info
    }
    fn log(&self, record: &log::Record<'_>) {
        if self.enabled(record.metadata()) {
            eprintln!("{}", record.args());
        }
    }
    fn flush(&self) {}
}
// This editor has no parallel background workloads.
struct UiWorker(iced::futures::executor::ThreadPool);
impl iced::Executor for UiWorker {
    fn new() -> std::io::Result<Self> {
        iced::futures::executor::ThreadPoolBuilder::new()
            .pool_size(1)
            .create()
            .map(Self)
    }
    fn spawn(&self, task: impl Future<Output = ()> + Send + 'static) {
        self.0.spawn_ok(task)
    }
    fn block_on<T>(&self, task: impl Future<Output = T>) -> T {
        iced::futures::executor::block_on(task)
    }
}
fn main() -> iced::Result {
    if std::env::var_os("ORBIT_RENDER_LOG").is_some() {
        let _ = log::set_logger(&AdapterLog);
        log::set_max_level(log::LevelFilter::Info);
    }
    iced::application(App::boot, App::update, App::view)
        .title(|a: &App| {
            a.i18n
                .t(
                    "settings-title",
                    &[(
                        "renderer",
                        orbit_settings::i18n::Arg::S(
                            if cfg!(feature = "gpu") {
                                "wgpu"
                            } else {
                                "tiny-skia"
                            }
                            .into(),
                        ),
                    )],
                )
                .replace(['\u{2068}', '\u{2069}'], "")
        })
        .executor::<UiWorker>()
        .antialiasing(std::env::var_os("ORBIT_NO_MSAA").is_none())
        .theme(|_: &App| Theme::Dark)
        .window_size((850., 630.))
        .window(iced::window::Settings {
            size: iced::Size::new(850., 630.),
            min_size: Some(iced::Size::new(790., 520.)),
            ..Default::default()
        })
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hit_test() {
        let c = Settings::parse(DEFAULTS.as_bytes()).unwrap();
        let b = Rectangle::new(Point::new(10., 10.), iced::Size::new(400., 400.));
        let at = |x, y| c.sector_at(b, mouse::Cursor::Available(Point::new(x, y)));
        assert_eq!(at(210., 210.), None);
        assert_eq!(at(209., 100.), Some(0));
        assert_eq!(at(211., 100.), Some(0));
        assert_eq!(at(320., 210.), Some(2));
        assert_eq!(at(210., 15.), None);
        assert_eq!(at(250., 113.), None);
    }
    #[test]
    fn round_trip_and_conflict() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("settings.json");
        let mut c = Settings::parse(DEFAULTS.as_bytes()).unwrap();
        c.extra.insert("custom".into(), serde_json::json!({"n":1}));
        let old = save(&p, None, &c).unwrap();
        c.sectors = 11;
        c.name = "Меню".into();
        save(&p, Some(&old), &c).unwrap();
        assert_eq!(Settings::parse(&fs::read(&p).unwrap()).unwrap(), c);
        assert!(save(&p, Some(&old), &c).is_err());
        assert_eq!(Settings::parse(&fs::read(&p).unwrap()).unwrap(), c);
    }
    #[test]
    fn settings_app_default_name_localised_only_on_create() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = App {
            i18n: orbit_settings::i18n::Localiser::new(
                "en",
                &[],
                &orbit_settings::i18n::PackSet::builtin(),
            ),
            path: dir.path().join("menu.json"),
            cfg: Settings::parse(DEFAULTS.as_bytes()).unwrap(),
            original: None,
            failure: None,
            status: String::new(),
            blocked: false,
        };
        app.reload();
        assert_eq!(app.cfg.name, "My menu");
        app.cfg.name = "Saved name".into();
        app.update(Msg::Save);
        app.i18n = orbit_settings::i18n::Localiser::new(
            "ru",
            &[],
            &orbit_settings::i18n::PackSet::builtin(),
        );
        app.reload();
        assert_eq!(app.cfg.name, "Saved name");
    }
    #[test]
    fn repaint_only_on_sector_change() {
        let app = App {
            i18n: orbit_settings::i18n::Localiser::new(
                "en",
                &[],
                &orbit_settings::i18n::PackSet::builtin(),
            ),
            path: PathBuf::new(),
            cfg: Settings::parse(DEFAULTS.as_bytes()).unwrap(),
            original: None,
            failure: None,
            status: String::new(),
            blocked: false,
        };
        let b = Rectangle::new(Point::ORIGIN, iced::Size::new(400., 400.));
        let mut state = Preview::default();
        let mut changes = 0;
        for i in 0..360 {
            let angle = (i as f32).to_radians();
            let position = Point::new(200. + 110. * angle.cos(), 200. + 110. * angle.sin());
            let event = canvas::Event::Mouse(mouse::Event::CursorMoved { position });
            if canvas::Program::update(
                &app,
                &mut state,
                &event,
                b,
                mouse::Cursor::Available(position),
            )
            .is_some()
            {
                changes += 1;
            }
        }
        assert_eq!(changes, 17);
    }
    #[test]
    fn bad_data() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("bad.json");
        fs::write(&path, "{").unwrap();
        let mut app = App {
            i18n: orbit_settings::i18n::Localiser::new(
                "en",
                &[],
                &orbit_settings::i18n::PackSet::builtin(),
            ),
            path,
            cfg: Settings::parse(DEFAULTS.as_bytes()).unwrap(),
            original: None,
            failure: None,
            status: String::new(),
            blocked: false,
        };
        app.reload();
        assert!(app.blocked);
        app.update(Msg::Save);
        assert_eq!(fs::read_to_string(&app.path).unwrap(), "{");
        app.cfg.gap = 13;
        assert!(app.cfg.validate().is_err());
    }
}
