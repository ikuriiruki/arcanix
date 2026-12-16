//! Fixture-only authoring tool. No settings store, plugin process or RPC.
//! Only the bounded Package, immutable input and View cross the render queue.
use iced::{
    Center, Element, Fill, Size, Task,
    widget::{Space, column, container, mouse_area, row, scrollable, text, tooltip},
    window,
};
use orbit_settings::{
    i18n::{Arg, Localiser, PackSet},
    plugin_ui::{
        Effect, Epoch, Fixture, Package, Report, RunContext, Scope, Settings, Snapshot, View,
        WindowState,
        check::check_compiled,
        compile, read_package, render,
        view::{self, Ctx, UiMsg, ViewState},
    },
    theme::{
        ArcanixTheme, FONTS, Icon, Library, Surface,
        widget::{backdrop, chrome_options, chrome_press},
    },
};
use serde_json::Value;
use std::{
    collections::{BTreeMap, VecDeque},
    ffi::OsString,
    path::PathBuf,
    sync::Arc,
    time::UNIX_EPOCH,
};

#[cfg(test)]
#[allow(dead_code)]
#[path = "../arcanix-gallery/limits_panel.rs"]
mod limits_panel;
#[cfg(test)]
mod tests;

const SIZE: Size = Size::new(964., 704.);
const DARK: &str = "arcanix"; // i18n-ignore: built-in theme key
const LIGHT: &str = "arcanix-light"; // i18n-ignore: built-in theme key
const RU: &str = stringify!(ru);
const EN: &str = stringify!(en);
const XA: &str = "en-XA"; // i18n-ignore: pseudo-locale tag
const LANGS: [&str; 3] = [RU, EN, XA];
const THEMES: [&str; 2] = [DARK, LIGHT];
const BODY: &str = stringify!(body);
const STRONG: &str = stringify!(strong);
const CAPTION: &str = stringify!(caption);
const TITLE: &str = stringify!(title);
const PRIMARY: &str = "text.primary"; // i18n-ignore: DS colour token
const ACCENT: &str = stringify!(accent);
const LOG_LIMIT: usize = 64;
const WINDOW: &str = "--window"; // i18n-ignore: command line option
const FIXTURE: &str = "--fixture"; // i18n-ignore: command line option
const LANG: &str = "--lang"; // i18n-ignore: command line option
const THEME: &str = "--theme"; // i18n-ignore: command line option
type El<'a> = Element<'a, Msg, ArcanixTheme>;

#[derive(Default)]
struct Options {
    root: PathBuf,
    window: Option<String>,
    fixture: Option<String>,
    lang: Option<&'static str>,
    theme: Option<&'static str>,
}
impl Options {
    fn parse(mut args: impl Iterator<Item = OsString>) -> Option<Self> {
        let root = args.next()?;
        if root.is_empty() || root.to_string_lossy().starts_with('-') {
            return None;
        }
        let mut opt = Self {
            root: root.into(),
            ..Default::default()
        };
        while let Some(key) = args.next() {
            let val = args.next()?.into_string().ok()?;
            if val.is_empty() || val.starts_with('-') {
                return None;
            }
            match key.to_str()? {
                WINDOW if opt.window.is_none() => opt.window = Some(val),
                FIXTURE if opt.fixture.is_none() => opt.fixture = Some(val),
                LANG if opt.lang.is_none() => {
                    opt.lang = Some(LANGS.into_iter().find(|&v| v == val)?)
                }
                THEME if opt.theme.is_none() => {
                    opt.theme = Some(THEMES.into_iter().find(|&v| v == val)?)
                }
                _ => return None,
            }
        }
        Some(opt)
    }
}
#[derive(Debug)]
enum Failure {
    Usage(&'static str),
    Package(Vec<Report>),
}
fn localise(lang: &str) -> Localiser {
    let packs = PackSet::builtin();
    if lang == XA {
        Localiser::pseudo(&packs)
    } else {
        Localiser::new(lang, &[], &packs)
    }
}
fn builtin(id: &str) -> ArcanixTheme {
    let loaded = Library::scan(&[]).0.load(id);
    ArcanixTheme::from_loaded(&loaded, Default::default()).unwrap()
}
// Always derive the read-only semantic roots from the active shell theme.
// Fixture-provided variant tokens are not shell style overrides.
fn semantics(t: &ArcanixTheme) -> Value {
    let mut root = serde_json::Map::new();
    let mode = if t.light() {
        stringify!(light)
    } else {
        stringify!(dark)
    };
    root.insert(stringify!(mode).into(), mode.into());
    root.insert(ACCENT.into(), t.value(ACCENT).clone());
    let mut levels = serde_json::Map::new();
    for key in [
        stringify!(ok),
        stringify!(warn),
        stringify!(critical),
        stringify!(neutral),
    ] {
        let [r, g, b, a] = t.c(&format!("level.{key}")).into_rgba8(); // i18n-ignore: DS level tokens
        let color = format!("#{r:02X}{g:02X}{b:02X}{a:02X}"); // i18n-ignore: hexadecimal RGBA
        levels.insert(key.into(), color.into());
    }
    root.insert(stringify!(levels).into(), Value::Object(levels));
    Value::Object(root)
}

struct Session {
    state: WindowState,
    ui: ViewState,
    instance: u64,
}
struct Job {
    pkg: Arc<Package>,
    epoch: Epoch,
    window: String,
    fixture: String,
    local: Value,
    theme: Value,
    check: bool,
}
#[derive(Clone, Debug)]
struct Completed {
    epoch: Epoch,
    view: Arc<View>,
    checks: Option<Arc<Vec<Report>>>,
}
impl Job {
    fn run(self) -> Completed {
        let f = &self.pkg.fixtures[&self.fixture];
        let scope = Scope {
            snapshot: &f.snapshot,
            local: &self.local,
            settings: &f.settings,
            theme: &self.theme,
        };
        let view = Arc::new(render(&self.pkg, &self.window, &scope));
        // The initial background job also performs the package-wide check.
        // Never start a competing checker or rescan an editable directory.
        let checks = self.check.then(|| {
            let mut reports = Vec::new();
            check_compiled(&self.pkg, &mut reports);
            Arc::new(reports)
        });
        Completed {
            epoch: self.epoch,
            view,
            checks,
        }
    }
    fn task(self) -> Task<Msg> {
        Task::perform(async move { self.run() }, Msg::Done)
    }
}

#[derive(Clone, Debug)]
enum Msg {
    Template(Epoch, UiMsg),
    Window(String),
    Fixture(String),
    Theme(&'static str),
    Language(&'static str),
    Done(Completed),
    Opened(window::Id),
    Resize(window::Direction),
    Drag,
    Maximize,
    Minimize,
    Close,
}

// A short in-memory record only. Do not retain arbitrary plugin arguments,
// send a command, create an actual window or invoke a shell launcher.
enum Record {
    Action {
        id: String,
        row: Option<String>,
        revision: u64,
    },
    Open(String),
}
impl From<Effect> for Record {
    fn from(effect: Effect) -> Self {
        match effect {
            Effect::Action {
                id, row, revision, ..
            } => Self::Action { id, row, revision },
            Effect::Open { window } => Self::Open(window),
        }
    }
}

struct Preview {
    pkg: Arc<Package>,
    windows: Vec<String>,
    fixtures: Vec<String>,
    window: String,
    fixture: String,
    sessions: BTreeMap<String, Session>,
    rendered: Option<Arc<View>>,
    generation: u64,
    revision: u64,
    active: Option<Epoch>,
    pending: Option<Job>,
    theme: ArcanixTheme,
    tokens: Value,
    lang: &'static str,
    l: Localiser,
    effects: VecDeque<Record>,
    reports: Vec<Report>,
    checked: bool,
    last_error: Option<Report>,
    win: Option<window::Id>,
}

impl Preview {
    fn load(opts: Options) -> Result<(Self, Job), Failure> {
        let files = read_package(&opts.root).map_err(Failure::Package)?;
        let (pkg, reports) = compile(files);
        let Some(mut pkg) = pkg else {
            return Err(Failure::Package(reports));
        };
        // An author need not supply fixtures before inspecting the skeleton.
        if pkg.fixtures.is_empty() {
            let settings =
                Settings::validate(&pkg.manifest.fields, Default::default(), Default::default())
                    .map_err(|kind| {
                        Failure::Package(vec![Report::new(kind, stringify!(settings))])
                    })?;
            pkg.fixtures.insert(
                stringify!(loading).into(),
                Fixture {
                    snapshot: Snapshot::Loading,
                    settings,
                    clock: UNIX_EPOCH,
                    locale: None,
                    tokens: Value::Object(Default::default()),
                    actions: Default::default(),
                },
            );
        }
        let mut windows = pkg.windows.keys().cloned().collect::<Vec<_>>();
        windows.sort_by_key(|name| name != stringify!(popup));
        let window = opts
            .window
            .or_else(|| windows.first().cloned())
            .filter(|v| pkg.windows.contains_key(v))
            .ok_or(Failure::Usage("preview-window-missing"))?;
        let mut fixtures = pkg.fixtures.keys().cloned().collect::<Vec<_>>();
        let names = [
            stringify!(default),
            stringify!(empty),
            stringify!(long),
            stringify!(error),
            stringify!(stale),
        ];
        fixtures.sort_by_key(|name| names.iter().position(|k| k == name).unwrap_or(names.len()));
        let fixture = opts.fixture.unwrap_or_else(|| fixtures[0].clone());
        let Some(f) = pkg.fixtures.get(&fixture) else {
            return Err(Failure::Usage("preview-fixture-missing"));
        };
        let lang = opts
            .lang
            .or_else(|| {
                let tag = f.locale.as_deref()?;
                LANGS.into_iter().find(|k| k.eq_ignore_ascii_case(tag))
            })
            .unwrap_or(EN);
        let theme = builtin(opts.theme.unwrap_or(DARK));
        let tokens = semantics(&theme);
        let session = Session {
            state: WindowState::new(&pkg.windows[&window]),
            ui: ViewState::new(&pkg.images),
            instance: 1,
        };
        let mut p = Self {
            pkg: Arc::new(pkg),
            windows,
            fixtures,
            sessions: BTreeMap::from([(window.clone(), session)]),
            window,
            fixture,
            rendered: None,
            generation: 0,
            revision: 1,
            active: None,
            pending: None,
            theme,
            tokens,
            lang,
            l: localise(lang),
            effects: VecDeque::new(),
            reports,
            checked: false,
            last_error: None,
            win: None,
        };
        let first = p.request().unwrap();
        Ok((p, first))
    }

    fn session(&self) -> &Session {
        &self.sessions[&self.window]
    }

    fn request(&mut self) -> Option<Job> {
        self.generation = self.generation.checked_add(1)?;
        let session = self.sessions.get_mut(&self.window)?;
        session.state.cancel();
        let epoch = Epoch::new(
            &self.pkg.windows[&self.window],
            self.generation,
            session.instance,
            self.revision,
        );
        let job = Job {
            epoch,
            pkg: self.pkg.clone(),
            window: self.window.clone(),
            fixture: self.fixture.clone(),
            local: session.state.local.clone(),
            theme: self.tokens.clone(),
            check: self.generation == 1,
        };
        if self.active.is_some() {
            self.pending = Some(job);
            return None;
        }
        self.active = Some(job.epoch.clone());
        Some(job)
    }

    fn done(&mut self, completed: Completed) -> Option<Job> {
        let Completed {
            epoch,
            view,
            checks,
        } = completed;
        // A duplicate or foreign completion cannot retire the active job.
        if self.active.as_ref() != Some(&epoch) {
            return None;
        }
        self.active = None;
        // Diagnostics belong to this immutable package, not the selected
        // fixture. Keep them even if the first view has been superseded.
        if let Some(reports) = checks {
            self.reports.extend(Arc::unwrap_or_clone(reports));
            self.checked = true;
        }
        if let Some(next) = self.pending.take() {
            self.active = Some(next.epoch.clone());
            return Some(next);
        }
        if epoch.generation != self.generation || epoch.revision != self.revision {
            return None;
        }
        let state = &mut self.sessions.get_mut(&self.window)?.state;
        if state.on_data(&self.pkg, &self.window, &view, epoch.clone()) {
            // Re-anchoring changed a local. Keep input disabled through the
            // next generation, without changing the snapshot revision.
            return self.request();
        }
        if state.epoch() == Some(&epoch) {
            self.rendered = Some(view)
        }
        None
    }

    fn dispatch(&mut self, epoch: Epoch, msg: UiMsg) -> Option<Job> {
        if self.active.is_some()
            || epoch.generation != self.generation
            || epoch.revision != self.revision
        {
            return None;
        }
        let s = self.sessions.get_mut(&self.window)?;
        if s.state.epoch() != Some(&epoch) {
            return None;
        }
        let f = &self.pkg.fixtures[&self.fixture];
        let cx = RunContext {
            epoch: &epoch,
            snapshot: &f.snapshot,
            settings: &f.settings,
            theme: &self.tokens,
            actions: &f.actions,
        };
        match msg.dispatch(&mut s.state, &self.pkg, &cx, &s.ui) {
            Ok(Some(effect)) => {
                if self.effects.len() == LOG_LIMIT {
                    self.effects.pop_back();
                }
                self.effects.push_front(effect.into());
            }
            Err(report) => self.last_error = Some(report),
            Ok(None) => {}
        }
        if s.state.needs_render() {
            return self.request();
        }
        None
    }

    // Only a render job can result from plugin input. Administrative
    // window commands come exclusively from the host's own chrome.
    fn handle(&mut self, msg: Msg) -> Option<Job> {
        match msg {
            Msg::Done(done) => self.done(done),
            Msg::Template(epoch, event) => self.dispatch(epoch, event),
            Msg::Window(name) if self.window != name => {
                let t = self.pkg.windows.get(&name)?;
                self.sessions.get_mut(&self.window)?.state.cancel();
                if !self.sessions.contains_key(&name) {
                    let session = Session {
                        state: WindowState::new(t),
                        ui: self.session().ui.other_window(),
                        instance: self.sessions.len() as u64 + 1,
                    };
                    self.sessions.insert(name.clone(), session);
                }
                self.window = name;
                self.rendered = None;
                self.last_error = None;
                self.request()
            }
            Msg::Fixture(name) if self.fixture != name && self.pkg.fixtures.contains_key(&name) => {
                self.revision = self.revision.checked_add(1)?;
                self.fixture = name;
                self.rendered = None;
                self.last_error = None;
                self.request()
            }
            Msg::Language(tag) if LANGS.contains(&tag) && self.lang != tag => {
                self.sessions.get_mut(&self.window)?.state.cancel();
                // Labels are deferred to the UI pass. No new data, no
                // remount, and no widget or localiser sent to a worker.
                self.lang = tag;
                self.l = localise(tag);
                None
            }
            Msg::Theme(id) if THEMES.contains(&id) && self.theme.light() != (id == LIGHT) => {
                self.theme = builtin(id);
                self.tokens = semantics(&self.theme);
                self.request()
            }
            _ => None,
        }
    }

    fn update(&mut self, msg: Msg) -> Task<Msg> {
        match msg {
            Msg::Opened(id) => {
                self.win = Some(id);
                Task::none()
            }
            Msg::Close => iced::exit(),
            Msg::Resize(dir) => self
                .win
                .map_or_else(Task::none, |id| window::drag_resize(id, dir)),
            Msg::Drag => self.win.map_or_else(Task::none, window::drag),
            Msg::Maximize => self.win.map_or_else(Task::none, window::toggle_maximize),
            Msg::Minimize => self
                .win
                .map_or_else(Task::none, |id| window::minimize(id, true)),
            _ => self.handle(msg).map_or_else(Task::none, Job::task),
        }
    }

    fn tr(&self, id: &str) -> String {
        self.l.t(id, &[])
    }
    fn panel(&self) -> El<'_> {
        let s = self.session();
        let (Some(v), Some(epoch)) = (&self.rendered, s.state.epoch()) else {
            return container(self.theme.text(BODY, self.tr("preview-loading")))
                .class(Surface::Panel)
                .width(380)
                .padding(16)
                .into();
        };
        let cx = Ctx {
            theme: &self.theme,
            l: &self.l,
            strings: &self.pkg.strings,
            images: &self.pkg.images,
            state: &s.state,
            now: self.pkg.fixtures[&self.fixture].clock,
            ui: &s.ui,
        };
        view::panel(v, cx, move |msg| Msg::Template(epoch.clone(), msg))
    }

    fn header(&self) -> El<'_> {
        let t = &self.theme;
        let title = mouse_area(
            container(
                row![
                    t.icon(Icon::Controls, 22., t.c(ACCENT)),
                    t.text(TITLE, self.tr("preview-title")),
                ]
                .align_y(Center)
                .spacing(10),
            )
            .align_y(Center)
            .width(Fill)
            .height(42),
        )
        .on_press(Msg::Drag)
        .on_double_click(Msg::Maximize);
        let action = |key, icon, msg| {
            tooltip(
                chrome_press(t, key, t.icon(icon, 18., t.c(PRIMARY)), msg),
                t.text(CAPTION, self.tr(key)),
                tooltip::Position::Bottom,
            )
        };
        row![
            title,
            action("window-minimise", Icon::Minimize, Msg::Minimize),
            action("window-close", Icon::Close, Msg::Close)
        ]
        .align_y(Center)
        .into()
    }

    fn framed(&self) -> El<'_> {
        let t = &self.theme;
        let m = &self.pkg.manifest;
        let identity = column![
            t.text(STRONG, isolated(&m.id, 24))
                .wrapping(text::Wrapping::WordOrGlyph),
            t.text(CAPTION, isolated(&m.publisher, 24))
                .wrapping(text::Wrapping::WordOrGlyph)
        ]
        .spacing(3)
        .width(Fill)
        .clip(true);
        let marker = container(
            t.text(CAPTION, self.tr("preview-plugin"))
                .class(Some(t.c(ACCENT))),
        )
        .class(Surface::Track)
        .padding([4, 8]);
        let frame = container(
            row![t.icon(Icon::Window, 22., t.c(ACCENT)), identity, marker]
                .align_y(Center)
                .spacing(10),
        )
        .width(380)
        .class(Surface::Card)
        .padding([12, 16])
        .clip(true);
        // A scrollable only activates its renderer layer when scrollbars
        // are visible. Put it on a clipped, non-base layer even for short
        // templates, so custom widgets cannot paint onto the host frame.
        let viewport = iced::widget::stack![
            Space::new().width(380).height(Fill),
            scrollable(self.panel()).height(Fill).width(380)
        ]
        .clip(true);
        column![frame, viewport].width(380).spacing(8).into()
    }

    fn choices(
        &self,
        key: &'static str,
        names: &[String],
        selected: &str,
        pick: fn(String) -> Msg,
    ) -> El<'static> {
        let labels = choice_labels(names);
        let index = names.iter().position(|v| v == selected).unwrap();
        let show_full = labels[index] != isolated(selected, selected.len());
        let names = names.to_vec();
        let options = chrome_options(&self.theme, key, labels, index, move |i| {
            pick(names[i].clone())
        });
        if show_full {
            let full = self
                .theme
                .text(CAPTION, isolated(selected, selected.len()))
                .wrapping(text::Wrapping::WordOrGlyph)
                .width(Fill);
            column![options, full].spacing(4).into()
        } else {
            options
        }
    }
    fn controls(&self) -> El<'_> {
        let t = &self.theme;
        let theme = chrome_options(
            t,
            "preview-theme",
            THEMES.map(str::to_owned).to_vec(),
            usize::from(t.light()),
            |i| Msg::Theme(THEMES[i]),
        );
        let language = chrome_options(
            t,
            "preview-language",
            vec![
                self.tr("language-ru"),
                self.tr("language-en"),
                self.tr("preview-locale"),
            ],
            LANGS.iter().position(|k| *k == self.lang).unwrap(),
            |i| Msg::Language(LANGS[i]),
        );
        let group = |label, control: El<'static>| {
            column![t.text(STRONG, self.tr(label)), control].spacing(6)
        };
        let choices = column![
            group(
                "preview-window",
                self.choices("preview-window", &self.windows, &self.window, Msg::Window)
            ),
            group(
                "preview-fixture",
                self.choices(
                    "preview-fixture",
                    &self.fixtures,
                    &self.fixture,
                    Msg::Fixture
                )
            ),
            group("preview-theme", theme),
            group("preview-language", language)
        ]
        .spacing(14);
        let logline = |s| t.text(BODY, s).wrapping(text::Wrapping::WordOrGlyph);
        let mut effects = column![t.text(TITLE, self.tr("preview-effects"))].spacing(8);
        if self.effects.is_empty() {
            effects = effects.push(
                t.text(CAPTION, self.tr("preview-empty-log"))
                    .wrapping(text::Wrapping::WordOrGlyph),
            );
        }
        for item in &self.effects {
            let line = match item {
                Record::Open(window) => self.l.t(
                    "preview-open",
                    &[(stringify!(window), Arg::S(isolated(window, 64)))],
                ),
                Record::Action { id, row, revision } => self.l.t(
                    "preview-action",
                    &[
                        (stringify!(id), Arg::S(isolated(id, 64))),
                        (
                            stringify!(row),
                            Arg::S(isolated(row.as_deref().unwrap_or("…"), 48)),
                        ),
                        (stringify!(revision), Arg::S(revision.to_string())),
                    ],
                ),
            };
            effects = effects.push(logline(line));
        }
        let mut diagnostics = column![t.text(TITLE, self.tr("preview-diagnostics"))].spacing(8);
        let active_error = match self.rendered.as_deref() {
            Some(View::Error(r))
                if !matches!(self.pkg.fixtures[&self.fixture].snapshot, Snapshot::Error) =>
            {
                Some(r)
            }
            _ => None,
        };
        let reports = self
            .last_error
            .iter()
            .chain(active_error)
            .chain(&self.reports);
        let count = reports.clone().count();
        if count == 0 {
            diagnostics = diagnostics.push(
                t.text(
                    CAPTION,
                    self.tr(if self.checked {
                        "preview-clean"
                    } else {
                        "preview-pending"
                    }),
                )
                .wrapping(text::Wrapping::WordOrGlyph),
            );
        }
        for r in reports.take(LOG_LIMIT) {
            diagnostics = diagnostics.push(logline(diagnostic(r, &self.l)));
        }
        if count > LOG_LIMIT {
            diagnostics = diagnostics.push(logline(self.l.t(
                "preview-more",
                &[(stringify!(count), Arg::S((count - LOG_LIMIT).to_string()))],
            )));
        }
        let section = |content| {
            container(content)
                .width(Fill)
                .class(Surface::Card)
                .padding(16)
                .clip(true)
        };
        scrollable(
            column![section(choices), section(effects), section(diagnostics)]
                .spacing(12)
                .padding([0, 10]),
        )
        .height(Fill)
        .width(Fill)
        .into()
    }
    fn view(&self) -> El<'_> {
        let body = container(
            column![
                self.header(),
                row![
                    container(self.framed()).center_x(Fill).height(Fill),
                    self.controls()
                ]
                .spacing(20)
                .height(Fill)
            ]
            .spacing(16),
        )
        .width(Fill)
        .height(Fill)
        .padding(20);
        iced::widget::stack![
            backdrop(&self.theme, stringify!(window), body.into()),
            grips()
        ]
        .into()
    }
}

// The manifest and fixture filenames are bounded ASCII identifiers.
// Prefer recognizable ends; in a collision, show the first portion after
// the shared prefix. If even that collides, reserve a short unique number.
fn choice_labels(names: &[String]) -> Vec<String> {
    const WIDTH: usize = 9;
    let short = names
        .iter()
        .map(|name| {
            if name.len() <= WIDTH {
                name.clone()
            } else {
                format!("{}…{}", &name[..4], &name[name.len() - 4..])
            }
        })
        .collect::<Vec<_>>();
    let mut groups = BTreeMap::<&str, (&str, usize, usize)>::new();
    for (name, label) in names.iter().zip(&short) {
        let (first, common, count) = groups.entry(label).or_insert((name, name.len(), 0));
        *common = first
            .bytes()
            .zip(name.bytes())
            .take(*common)
            .take_while(|(a, b)| a == b)
            .count();
        *count += 1;
    }
    let candidates = names
        .iter()
        .zip(short.iter())
        .map(|(name, label)| {
            let (_, prefix, count) = groups[label.as_str()];
            if count <= 1 {
                return label.clone();
            }
            let end = (prefix + WIDTH - 2).min(name.len());
            if end < name.len() {
                format!("…{}…", &name[prefix..end])
            } else {
                format!("…{}", &name[prefix..end])
            }
        })
        .collect::<Vec<_>>();
    let mut seen = BTreeMap::new();
    for label in &candidates {
        *seen.entry(label).or_insert(0usize) += 1;
    }
    candidates
        .iter()
        .enumerate()
        .map(|(i, label)| {
            if seen[label] > 1 {
                let index = i + 1;
                // None of the matched filename identifiers can contain '#'.
                isolated(
                    &format!("#{} · {}", index, &names[i][..3.min(names[i].len())]),
                    WIDTH,
                )
            } else {
                isolated(label, WIDTH)
            }
        })
        .collect()
}

fn isolated(value: &str, limit: usize) -> String {
    let mut chars = value.chars().filter(|c| {
        !c.is_control()
            && !matches!(
                c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{206f}'
            )
    });
    let mut label = String::from("\u{2068}");
    label.extend(chars.by_ref().take(limit));
    if chars.next().is_some() && limit > 0 {
        label.pop();
        label.push('…')
    }
    label.push('\u{2069}');
    label
}
fn diagnostic(report: &Report, l: &Localiser) -> String {
    let code = report.diag.kind.id().trim_start_matches("error-"); // i18n-ignore: stable diagnostic prefix
    format!(
        "{} · {}:{}:{} · {}",
        code,
        isolated(&report.file, 112),
        report.location.line,
        report.location.col,
        isolated(&l.diag(&report.diag), 256)
    )
}

// Same six-pixel edge and corner targets as arcanix-gallery.
fn grips<'a>() -> El<'a> {
    use iced::mouse::Interaction as I;
    use window::Direction as D;
    let grip = |w: iced::Length, h: iced::Length, d: D, i: I| -> El<'a> {
        mouse_area(Space::new().width(w).height(h))
            .on_press(Msg::Resize(d))
            .interaction(i)
            .into()
    };
    let e = iced::Length::Fixed(6.);
    column![
        row![
            grip(e, e, D::NorthWest, I::ResizingDiagonallyDown),
            grip(Fill, e, D::North, I::ResizingVertically),
            grip(e, e, D::NorthEast, I::ResizingDiagonallyUp)
        ],
        row![
            grip(e, Fill, D::West, I::ResizingHorizontally),
            Space::new().width(Fill).height(Fill),
            grip(e, Fill, D::East, I::ResizingHorizontally)
        ]
        .height(Fill),
        row![
            grip(e, e, D::SouthWest, I::ResizingDiagonallyUp),
            grip(Fill, e, D::South, I::ResizingVertically),
            grip(e, e, D::SouthEast, I::ResizingDiagonallyDown)
        ]
    ]
    .into()
}

fn main() -> iced::Result {
    let opts = Options::parse(std::env::args_os().skip(1));
    let language = opts.as_ref().and_then(|o| o.lang);
    let initial = opts
        .ok_or(Failure::Usage("preview-usage"))
        .and_then(Preview::load)
        .unwrap_or_else(|error| {
            let l = language.map(localise).unwrap_or_else(|| {
                Localiser::new(
                    stringify!(system),
                    &sys_locale::get_locales().collect::<Vec<_>>(),
                    &PackSet::builtin(),
                )
            });
            match error {
                Failure::Usage(id) => {
                    eprintln!("{}", l.t(id, &[]));
                    std::process::exit(2)
                }
                Failure::Package(reports) => {
                    for r in reports {
                        eprintln!("{}", diagnostic(&r, &l))
                    }
                    std::process::exit(1)
                }
            }
        });
    let font = initial.0.theme.font(BODY);
    let boot = std::cell::RefCell::new(Some(initial));
    let app = iced::application(
        move || {
            let (p, job) = boot.take().unwrap();
            (p, job.task())
        },
        Preview::update,
        Preview::view,
    )
    .title(|p: &Preview| p.tr("preview-title"))
    .theme(|p: &Preview| p.theme.clone())
    .subscription(|_| window::open_events().map(Msg::Opened))
    .default_font(font)
    .window(window::Settings {
        size: SIZE,
        min_size: Some(Size::new(868., 520.)),
        decorations: false,
        resizable: true,
        ..Default::default()
    });
    FONTS.into_iter().fold(app, |app, f| app.font(f)).run()
}
