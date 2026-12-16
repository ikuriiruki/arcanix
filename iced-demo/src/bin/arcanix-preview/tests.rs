use super::*;
use iced::{
    Event, Point, Rectangle, Renderer, Size,
    advanced::{
        Layout, Shell, clipboard, layout, mouse,
        renderer::{Headless, Style},
        text::{self, Paragraph},
        widget::{Id, Operation, Tree, operation::Focusable, tree},
    },
    futures::FutureExt,
    keyboard::{self, Key, key::Named},
};
use orbit_settings::plugin_ui::{Activation, VNode};
use std::{path::Path, sync::Once, time::Instant};

const ROOT: &str = "plugins/agent-limits";
fn options(args: &[&str]) -> Options {
    Options::parse(args.iter().map(Into::into)).unwrap()
}
fn boot(args: &[&str]) -> (Preview, Job) {
    Preview::load(options(args)).unwrap()
}
fn ready(args: &[&str]) -> Preview {
    let (mut p, job) = boot(args);
    drain(&mut p, Some(job));
    p
}
// Drive the same queue and completion reducer as Task::perform without a
// display server or event loop. Rendering must not require UI-thread values.
fn drain(p: &mut Preview, mut job: Option<Job>) {
    for _ in 0..4 {
        let Some(next) = job else { return };
        let result = std::thread::spawn(move || next.run()).join().unwrap();
        job = p.handle(Msg::Done(result));
    }
    assert!(job.is_none(), "unbounded reconciliation");
}
fn send(p: &mut Preview, msg: Msg) {
    let job = p.handle(msg);
    drain(p, job)
}

fn renderer(t: &ArcanixTheme) -> Renderer {
    static FONTS_LOADED: Once = Once::new();
    FONTS_LOADED.call_once(|| {
        let mut fs = iced::advanced::graphics::text::font_system()
            .write()
            .unwrap();
        for f in FONTS {
            fs.load_font(f.into());
        }
    });
    <Renderer as Headless>::new(t.font("body"), iced::Pixels(15.), Some("tiny-skia"))
        .now_or_never()
        .flatten()
        .unwrap()
}

#[derive(Default)]
struct Frame {
    controls: Vec<(Id, Rectangle, bool)>,
    text: Vec<String>,
    observed: Vec<String>,
    overflow: Vec<String>,
    pixels: Vec<u8>,
    size: Size<u32>,
}
impl Operation for Frame {
    fn traverse(&mut self, f: &mut dyn FnMut(&mut dyn Operation)) {
        f(self)
    }
    fn text(&mut self, _: Option<&Id>, _: Rectangle, label: &str) {
        self.observed.push(label.to_owned())
    }
    fn focusable(&mut self, id: Option<&Id>, b: Rectangle, s: &mut dyn Focusable) {
        self.controls.push((id.unwrap().clone(), b, s.is_focused()));
    }
}
impl Frame {
    fn save(&self, name: &str) {
        if let Some(dir) = std::env::var_os("ARCANIX_HEADLESS_DIR") {
            image::save_buffer(
                Path::new(&dir).join(format!("{name}.png")),
                &self.pixels,
                self.size.width,
                self.size.height,
                image::ColorType::Rgba8,
            )
            .unwrap()
        }
    }
    fn rows(&self) -> Vec<f32> {
        assert_eq!(self.controls.len(), 5);
        self.controls[..4]
            .iter()
            .map(|(_, b, _)| b.height)
            .collect()
    }
    // DS controls do not expose their descendants to Operation::text.
    // Inspect the actual laid-out paragraphs, including the text inside
    // detail presses and each segment. Containers add layout nodes but no
    // state, and event gates add state but no layout. Collapse both kinds
    // of transparent wrapper before pairing the child lists.
    fn inspect(&mut self, mut tree: &Tree, mut node: &layout::Node) {
        type P = <Renderer as text::Renderer>::Paragraph;
        type Plain = text::paragraph::Plain<P>;
        while let [child] = &tree.children[..] {
            tree = child;
        }
        while let [child] = node.children() {
            node = child;
        }
        if tree.tag == tree::Tag::of::<Plain>() {
            let paragraph = tree.state.downcast_ref::<Plain>();
            let mut spec = paragraph.as_text();
            let actual = node.size();
            self.text.push(spec.content.to_owned());
            spec.bounds.height = f32::INFINITY;
            let natural = P::with_text(spec).min_bounds();
            if natural.width > actual.width + 0.1 || natural.height > actual.height + 0.1 {
                self.overflow.push(format!(
                    "{:?}: {natural:?} > {actual:?}",
                    paragraph.content()
                ));
            }
        }
        assert_eq!(tree.children.len(), node.children().len());
        for (c, n) in tree.children.iter().zip(node.children()) {
            self.inspect(c, n)
        }
    }
}
fn draw<M>(
    mut el: Element<'_, M, ArcanixTheme>,
    theme: &ArcanixTheme,
    max: Size,
    inspect: bool,
) -> Frame {
    let mut r = renderer(theme);
    let mut tree = Tree::new(&el);
    let w = el.as_widget_mut();
    let node = w.layout(&mut tree, &r, &layout::Limits::new(Size::ZERO, max));
    let size = Size::new(
        node.size().width.ceil() as u32,
        node.size().height.ceil() as u32,
    );
    let mut out = Frame {
        size,
        ..Default::default()
    };
    w.operate(&mut tree, Layout::new(&node), &r, &mut out);
    if inspect {
        out.inspect(&tree, &node)
    }
    w.draw(
        &tree,
        &mut r,
        theme,
        &Style {
            text_color: theme.c("text.primary"),
        },
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &Rectangle::with_size(max),
    );
    out.pixels = Headless::screenshot(&mut r, size, 1., theme.backdrop());
    out
}
fn panel(p: &Preview) -> Frame {
    draw(p.panel(), &p.theme, Size::new(380., 2000.), true)
}
fn full(p: &Preview) -> Frame {
    draw(p.view(), &p.theme, SIZE, false)
}

#[test]
fn reference_matches_gallery() {
    for (id, name) in [(DARK, "dark"), (LIGHT, "light")] {
        let p = ready(&[ROOT, "--theme", id, "--lang", "ru", "--fixture", "default"]);
        assert!(p.reports.is_empty());
        assert_eq!(
            p.pkg.fixtures["default"].clock,
            orbit_settings::plugin_ui::parse_utc("2026-12-13T12:00:00Z").unwrap()
        );
        let reference = limits_panel::panel(&p.theme, &p.l, &limits_panel::State::default());
        let expected = draw(reference, &p.theme, Size::new(380., 2000.), true);
        let got = panel(&p);
        assert_eq!(got.size, expected.size);
        assert_eq!(got.size.width, 380);
        assert!(got.size.height < 2000);
        assert_eq!(got.controls.len(), 5);
        for f in [&got, &expected] {
            let rows = &f.controls;
            assert_eq!(rows[0].1.x, 16.);
            assert_eq!(rows[0].1.y, 16.);
            assert_eq!(rows[4].1.width, 348.);
            assert!(rows[4].1.y - rows[3].1.y - rows[3].1.height > 100.);
            assert_eq!(
                (rows[4].1.y + rows[4].1.height + 16.).ceil() as u32,
                f.size.height
            );
            assert!(f.text.iter().filter(|v| v.as_str() == "Claude").count() >= 2);
            for v in [0., 10., 98., 100., 77.] {
                assert!(f.text.contains(&p.l.number("format-percent", v, 0)));
            }
        }
        let count = (got.size.width * got.size.height) as usize;
        assert_eq!(got.pixels.len(), 4 * count);
        assert_eq!(expected.pixels.len(), 4 * count);
        let equal = got
            .pixels
            .chunks_exact(4)
            .zip(expected.pixels.chunks_exact(4))
            .filter(|(a, b)| a.iter().zip(*b).all(|(&x, &y)| x.abs_diff(y) <= 8))
            .count();
        eprintln!(
            "{id} {:?}: {equal}/{count} = {:.5}%",
            got.size,
            100. * equal as f64 / count as f64
        );
        got.save(&format!("arcanix-preview-panel-{name}-ru"));
        expected.save(&format!("arcanix-gallery-panel-{name}-ru"));
        full(&p).save(&format!("arcanix-preview-{name}-ru"));
        assert!(equal * 100 >= 99 * count);
    }
}

fn events(p: &mut Preview, events: impl IntoIterator<Item = Event>, cursor: mouse::Cursor) {
    route(p, events, cursor, false)
}
fn route(
    p: &mut Preview,
    events: impl IntoIterator<Item = Event>,
    cursor: mouse::Cursor,
    host: bool,
) {
    let messages = {
        let r = renderer(&p.theme);
        let mut el = if host { p.view() } else { p.panel() };
        let mut tree = Tree::new(&el);
        let w = el.as_widget_mut();
        let vp = Rectangle::with_size(if host { SIZE } else { Size::new(380., 2000.) });
        let node = w.layout(&mut tree, &r, &layout::Limits::new(Size::ZERO, vp.size()));
        let mut messages = vec![];
        for event in events {
            w.update(
                &mut tree,
                &event,
                Layout::new(&node),
                cursor,
                &r,
                &mut clipboard::Null,
                &mut Shell::new(&mut messages),
                &vp,
            );
        }
        messages
    };
    for m in messages {
        send(p, m);
    }
}
fn click(p: &mut Preview, index: usize, x: f32) {
    let b = panel(p).controls[index].1;
    let left = mouse::Button::Left;
    events(
        p,
        [
            Event::Mouse(mouse::Event::ButtonPressed(left)),
            Event::Mouse(mouse::Event::ButtonReleased(left)),
        ],
        mouse::Cursor::Available(Point::new(b.x + x * b.width, b.center_y())),
    );
}
fn tab(p: &mut Preview, reverse: bool) {
    let key = Key::Named(Named::Tab);
    events(
        p,
        [Event::Keyboard(keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            repeat: false,
            text: None,
            physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Tab),
            location: keyboard::Location::Standard,
            modifiers: if reverse {
                keyboard::Modifiers::SHIFT
            } else {
                keyboard::Modifiers::empty()
            },
        })],
        mouse::Cursor::Unavailable,
    )
}
fn root(p: &Preview) -> &VNode {
    p.rendered.as_ref().unwrap().root().unwrap()
}
fn keys(p: &Preview) -> Vec<&str> {
    root(p).children[0]
        .children
        .iter()
        .map(|n| n.key.as_deref().unwrap())
        .collect()
}

#[test]
fn selection_and_sort() {
    let mut p = ready(&[ROOT]);
    assert_eq!(keys(&p), ["codex", "claude", "antigravity", "copilot"]);
    click(&mut p, 0, 0.5);
    assert_eq!(p.session().state.local["selected"], "codex");
    assert_eq!(root(&p).children[0].children[0].props["selected"], true);
    let frame = panel(&p);
    assert_eq!(frame.text.iter().filter(|s| *s == "Codex").count(), 2);
    assert!(frame.text.contains(&p.l.number("format-percent", 63., 0)));
    click(&mut p, 4, 0.75);
    assert_eq!(p.session().state.local["sort"], "used");
    assert_eq!(keys(&p), ["copilot", "antigravity", "claude", "codex"]);
    assert_eq!(root(&p).children[0].children[3].props["selected"], true);
    assert_eq!(p.session().state.local["selected"], "codex");
    assert_eq!(p.session().state.revision, 1);
    assert_eq!(p.effects.len(), 1);
    full(&p).save("arcanix-preview-dark-ru-used");
}

#[test]
fn language_switch_keeps_state() {
    let mut p = ready(&[ROOT, "--lang", "ru"]);
    click(&mut p, 0, 0.5);
    let s = &p.session().state;
    let (focus, local) = (s.focus.clone().unwrap(), s.local.clone());
    send(&mut p, Msg::Language(EN));
    assert!(panel(&p).text.contains(&"Remaining".to_owned()));
    send(&mut p, Msg::Theme(LIGHT));
    assert_eq!(p.session().state.focus.as_ref(), Some(&focus));
    assert_eq!(p.session().state.local, local);
    assert_eq!(p.session().state.revision, 1);
    assert!(panel(&p).controls[0].2);
    assert!(p.theme.light());
    full(&p).save("arcanix-preview-light-en-codex");
}

#[test]
fn pseudo_fits_reference() {
    for id in [DARK, LIGHT] {
        let mut p = ready(&[ROOT, "--lang", "ru", "--theme", id]);
        let ru = panel(&p);
        assert!(ru.overflow.is_empty(), "{:?}", ru.overflow);
        send(&mut p, Msg::Language(XA));
        let pseudo = panel(&p);
        assert!(p.l.t("preview-title", &[]).starts_with("[!!"));
        assert!(pseudo.text.iter().any(|s| s.starts_with("[!!Remaining")));
        assert!(pseudo.overflow.is_empty(), "{:?}", pseudo.overflow);
        let line = text::LineHeight::default()
            .to_absolute(iced::Pixels(p.theme.n("font.body.size")))
            .0;
        for (a, b) in ru.rows().iter().zip(pseudo.rows()) {
            assert!((a - b).abs() <= line + 0.1, "{a} vs {b}");
        }
        send(&mut p, Msg::Fixture("long".into()));
        let long = panel(&p);
        assert!(long.overflow.is_empty(), "{:?}", long.overflow);
        assert!(
            long.text
                .iter()
                .any(|label| label.starts_with("Codex") && label.ends_with('…'))
        );
        for (a, b) in pseudo.rows().iter().zip(long.rows()) {
            assert!((a - b).abs() <= 0.1);
        }
        full(&p).save(&format!("arcanix-preview-{id}-en-XA-long"));
    }
}
#[test]
fn narrow_panel_detects_real_overflow() {
    let p = ready(&[ROOT, "--lang", XA]);
    let narrow = draw(p.panel(), &p.theme, Size::new(260., 2000.), true);
    assert_eq!(narrow.size.width, 260);
    assert!(!narrow.overflow.is_empty());
}

#[test]
fn stale_render_dropped() {
    let (mut p, first) = boot(&[ROOT]);
    let one = first.run();
    assert!(p.handle(Msg::Theme(LIGHT)).is_none());
    let two = p.handle(Msg::Done(one.clone())).unwrap().run();
    assert!(p.rendered.is_none());
    assert_eq!(two.epoch.generation, 2);
    send(&mut p, Msg::Done(two));
    let current = p.rendered.clone().unwrap();
    send(&mut p, Msg::Done(one));
    assert!(Arc::ptr_eq(&current, p.rendered.as_ref().unwrap()));
    assert_eq!(p.session().state.epoch().unwrap().generation, 2);
}
#[test]
fn single_active_render_and_latest_pending() {
    let (mut p, first) = boot(&[ROOT]);
    let active = p.active.clone().unwrap();
    assert_eq!(first.epoch, active);
    for f in ["long", "empty", "error", "stale"] {
        assert!(p.handle(Msg::Fixture(f.into())).is_none());
        assert_eq!(p.active.as_ref(), Some(&active));
        assert_eq!(p.pending.as_ref().unwrap().fixture, f);
    }
    let one = first.run();
    let next = p.handle(Msg::Done(one.clone())).unwrap();
    assert_eq!(next.epoch.generation, 5);
    assert_eq!(next.fixture, "stale");
    assert!(p.pending.is_none());
    assert!(p.handle(Msg::Done(one)).is_none());
    assert_eq!(p.active.as_ref(), Some(&next.epoch));
    drain(&mut p, Some(next));
    assert!(matches!(p.rendered.as_deref(), Some(View::Stale(_))));
    assert!(p.active.is_none() && p.pending.is_none());
}

#[test]
fn effects_logged_not_run() {
    // A private child *test harness* supplies a real, empty config root
    // without mutating the environment of the parallel test runner.
    if std::env::var_os("ARCANIX_TEST_PROFILE").is_none() {
        let dir = tempfile::tempdir().unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::effects_logged_not_run"])
            .env("ARCANIX_CONFIG_DIR", dir.path())
            .env("ARCANIX_TEST_PROFILE", "1")
            .output()
            .unwrap();
        assert!(child.status.success(), "{child:?}");
        assert_eq!(dir.path().read_dir().unwrap().count(), 0);
        return;
    }
    let mut p = ready(&[ROOT]);
    assert!(p.effects.is_empty());
    click(&mut p, 0, 0.5);
    assert_eq!(p.effects.len(), 1);
    assert!(matches!(p.effects.front(),
        Some(Record::Action {id, row:Some(row),revision:1}) if id=="load-details" && row=="codex"));
    send(&mut p, Msg::Language(XA));
    send(&mut p, Msg::Theme(LIGHT));
    for f in ["long", "empty", "error", "stale"] {
        send(&mut p, Msg::Fixture(f.into()));
        assert!(!full(&p).pixels.is_empty());
    }
    assert_eq!(p.effects.len(), 1);
}

fn copy_reference() -> tempfile::TempDir {
    fn copy(src: &Path, dst: &Path) {
        std::fs::create_dir_all(dst).unwrap();
        for entry in src.read_dir().unwrap() {
            let e = entry.unwrap();
            let path = dst.join(e.file_name());
            if e.path().is_dir() {
                copy(&e.path(), &path)
            } else {
                std::fs::copy(e.path(), path).unwrap();
            }
        }
    }
    let d = tempfile::tempdir().unwrap();
    copy(Path::new(ROOT), d.path());
    d
}
#[test]
fn refresh_reorders_focus_and_reanchors_selection() {
    let dir = copy_reference();
    let mut f: Value = serde_json::from_slice(include_bytes!(
        "../../../plugins/agent-limits/preview/default.json"
    ))
    .unwrap();
    let accounts = f["data"]["accounts"].as_array_mut().unwrap();
    accounts[0]["remaining"] = Value::from(99);
    std::fs::write(dir.path().join("preview/reordered.json"), f.to_string()).unwrap();
    f["data"]["accounts"].as_array_mut().unwrap().remove(0);
    std::fs::write(dir.path().join("preview/removed.json"), f.to_string()).unwrap();
    let mut p = ready(&[dir.path().to_str().unwrap()]);
    click(&mut p, 0, 0.5);
    let focus = p.session().state.focus.clone().unwrap();
    let old = p.session().state.epoch().unwrap().clone();
    send(&mut p, Msg::Fixture("reordered".into()));
    assert_eq!(keys(&p), ["claude", "antigravity", "codex", "copilot"]);
    assert_eq!(p.session().state.focus.as_ref(), Some(&focus));
    assert!(panel(&p).controls[2].2);
    send(&mut p, Msg::Fixture("removed".into()));
    assert!(p.session().state.focus.is_none());
    assert_eq!(p.session().state.local["selected"], "copilot");
    assert_eq!(root(&p).children[0].children[2].props["selected"], true);
    assert_eq!(p.session().state.revision, 3);
    for m in [
        UiMsg::Press(focus.clone(), Activation::Pointer),
        UiMsg::Release(focus, Activation::Pointer),
    ] {
        send(&mut p, Msg::Template(old.clone(), m));
    }
    assert_eq!(p.effects.len(), 1);
    send(&mut p, Msg::Fixture("empty".into()));
    assert!(p.session().state.local["selected"].is_null());
    assert_eq!(panel(&p).controls.len(), 1);
}

#[test]
fn windows_focus_and_fixture_states() {
    let d = copy_reference();
    let add = |file: &str, content: &str| std::fs::write(d.path().join(file), content).unwrap();
    let manifest = include_str!("../../../plugins/agent-limits/plugin.toml");
    add(
        "plugin.toml",
        &manifest.replace("[ui]", "[ui]\nwindows = { second = \"ui/second.xml\" }"),
    );
    add(
        "ui/second.xml",
        r#"<window format="1" kind="window"><column>
        <button text="First" on-click="open('second')"/>
        <button text="Disabled" enabled="false" on-click="open('second')"/>
        <button text="Hidden" if="false" on-click="open('second')"/>
        <button text="Last" on-click="open('second')"/>
        <text expr-text="theme.mode"/>
    </column></window>"#,
    );
    add(
        "preview/loading.json",
        r#"{"clock":"2026-12-13T12:00:00Z"}"#,
    );
    let mut p = ready(&[d.path().to_str().unwrap(), "--window", "second"]);
    assert_eq!(panel(&p).controls.len(), 2);
    assert!(panel(&p).text.contains(&"dark".to_owned()));
    for (reverse, i) in [(false, 0), (false, 1), (false, 0), (true, 1), (true, 0)] {
        tab(&mut p, reverse);
        assert!(panel(&p).controls[i].2);
    }
    click(&mut p, 1, 0.5);
    assert!(matches!(p.effects.front(),Some(Record::Open(s)) if s=="second"));
    send(&mut p, Msg::Window("popup".into()));
    click(&mut p, 0, 0.5);
    send(&mut p, Msg::Window("second".into()));
    send(&mut p, Msg::Theme(LIGHT));
    assert!(panel(&p).text.contains(&"light".to_owned()));
    send(&mut p, Msg::Window("popup".into()));
    assert_eq!(p.session().state.local["selected"], "codex");
    send(&mut p, Msg::Fixture("loading".into()));
    assert!(matches!(p.rendered.as_deref(), Some(View::Loading(_))));
    assert!(panel(&p).controls.is_empty());
    send(&mut p, Msg::Fixture("error".into()));
    assert!(matches!(p.rendered.as_deref(), Some(View::Error(_))));
    assert!(panel(&p).text.contains(&p.l.t("ui-error-state", &[])));
    send(&mut p, Msg::Fixture("stale".into()));
    assert!(matches!(p.rendered.as_deref(), Some(View::Stale(_))));
    assert!(panel(&p).text.contains(&p.l.t("ui-stale-state", &[])));
}

#[test]
fn command_line_and_header_isolation() {
    for args in [
        vec![ROOT, "--lang", "fr"],
        vec![ROOT, "--theme", "other"],
        vec![ROOT, "--window"],
        vec![ROOT, "--fixture", "default", "--fixture", "empty"],
        vec![ROOT, "--wrong", "x"],
    ] {
        assert!(Options::parse(args.into_iter().map(Into::into)).is_none());
    }
    for option in ["--fixture", "--window"] {
        assert!(Preview::load(options(&[ROOT, option, "not-declared"])).is_err());
    }
    let label = isolated(&format!("\u{202e}a\nb\u{2069}{}", "W".repeat(300)), 16);
    assert!(label.starts_with('\u{2068}') && label.ends_with('\u{2069}'));
    assert_eq!(label.matches('\u{2069}').count(), 1);
    assert!(!label.contains(['\u{202e}', '\n']));
    assert!(label.chars().count() <= 18);
}
#[test]
fn headless_first_frame() {
    let start = Instant::now();
    let p = ready(&[ROOT]);
    let frame = full(&p);
    let elapsed = start.elapsed();
    assert_eq!(frame.size, Size::new(SIZE.width as u32, SIZE.height as u32));
    assert_eq!(p.reports.len(), 0);
    assert!(matches!(p.rendered.as_deref(), Some(View::Ready(_))));
    assert!(frame.controls.len() >= 10);
    eprintln!("headless first frame: {elapsed:?}");
}

#[test]
fn language_control_keeps_live_focus() {
    let mut p = ready(&[ROOT, "--lang", "ru"]);
    click(&mut p, 0, 0.5);
    let focus = p.session().state.focus.clone().unwrap();
    let language = full(&p)
        .controls
        .into_iter()
        .find(|(id, _, _)| *id == Id::from("preview-language"))
        .unwrap()
        .1;
    let left = mouse::Button::Left;
    route(
        &mut p,
        [
            Event::Mouse(mouse::Event::ButtonPressed(left)),
            Event::Mouse(mouse::Event::ButtonReleased(left)),
        ],
        mouse::Cursor::Available(language.center()),
        true,
    );
    assert_eq!(p.lang, EN);
    assert_eq!(p.session().state.local["selected"], "codex");
    assert_eq!(p.session().state.focus.as_ref(), Some(&focus));
    assert!(panel(&p).controls[0].2);
    assert_eq!(p.effects.len(), 1);
}

#[test]
fn diagnostics_check_the_loaded_package_even_after_an_edit() {
    let d = copy_reference();
    let popup = d.path().join("ui/popup.xml");
    let src = std::fs::read_to_string(&popup).unwrap();
    std::fs::write(&popup, src.replace("data.accounts", "data.unknown")).unwrap();
    let expected = orbit_settings::plugin_ui::check(d.path());
    assert_eq!(expected.len(), 1);
    let (mut p, first) = boot(&[d.path().to_str().unwrap()]);
    std::fs::write(popup, "<bad/>").unwrap();
    assert!(p.handle(Msg::Fixture("error".into())).is_none());
    drain(&mut p, Some(first));
    assert!(p.checked);
    assert_eq!(p.reports.len(), 1);
    assert_eq!(p.reports[0].diag, expected[0].diag);
    assert_eq!(p.reports[0].location, expected[0].location);
    assert_eq!(p.reports[0].severity, expected[0].severity);
    assert!(diagnostic(&p.reports[0], &p.l).contains("ui/popup.xml"));
}
#[test]
fn no_fixtures_uses_skeleton_and_never_evaluates_missing_paths() {
    let dir = tempfile::tempdir().unwrap();
    for file in [
        "plugin.toml",
        "languages/en/main.ftl",
        "ui/popup.xml",
        "ui/components/account-row.xml",
        "ui/components/limit.xml",
        "icons/claude.svg",
        "icons/codex.svg",
        "icons/antigravity.svg",
        "icons/copilot.svg",
    ] {
        let target = dir.path().join(file);
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        std::fs::copy(Path::new(ROOT).join(file), target).unwrap();
    }
    let p = ready(&[dir.path().to_str().unwrap()]);
    assert!(matches!(p.rendered.as_deref(), Some(View::Loading(_))));
    assert!(p.reports.is_empty());
    assert!(panel(&p).controls.is_empty());
    assert!(p.effects.is_empty());
}
#[test]
fn unchanged_final_local_rearms_all_controls() {
    let dir = copy_reference();
    std::fs::write(
        dir.path().join("ui/popup.xml"),
        r#"<window format="1" kind="popup" local='{"flag":false,"selected":"claude"}'
            local-types='{"flag":"bool","selected":"string"}'><column gap="s">
            <toggle bind-value="local.flag" on-change="local.flag = false"/>
            <button text="Next" on-click="local.flag = true; action('load-details','next')"/>
        </column></window>"#,
    )
    .unwrap();
    let mut p = ready(&[dir.path().to_str().unwrap()]);
    let start = p.session().state.epoch().unwrap().clone();
    assert_eq!(panel(&p).controls.len(), 2);
    click(&mut p, 0, 0.5);
    assert_eq!(p.session().state.local["flag"], false);
    assert_eq!(p.session().state.epoch().unwrap().revision, start.revision);
    assert_eq!(
        p.session().state.epoch().unwrap().generation,
        start.generation + 1
    );
    assert_eq!(panel(&p).controls.len(), 2);
    click(&mut p, 1, 0.5);
    assert_eq!(p.session().state.local["flag"], true);
    assert!(matches!(p.effects.front(), Some(Record::Action { id, .. }) if id=="load-details"));
}

fn live_event(p: &Preview, tree: &mut Tree, event: Event, point: Option<Point>) -> Vec<Msg> {
    let r = renderer(&p.theme);
    let mut el = p.view();
    tree.diff(&el);
    let w = el.as_widget_mut();
    let vp = Rectangle::with_size(SIZE);
    let node = w.layout(tree, &r, &layout::Limits::new(Size::ZERO, SIZE));
    let mut messages = vec![];
    w.update(
        tree,
        &event,
        Layout::new(&node),
        point.map_or(mouse::Cursor::Unavailable, mouse::Cursor::Available),
        &r,
        &mut clipboard::Null,
        &mut Shell::new(&mut messages),
        &vp,
    );
    messages
}

fn kb(
    key: Named,
    physical: keyboard::key::Code,
    pressed: bool,
    modifiers: keyboard::Modifiers,
) -> Event {
    let key = Key::Named(key);
    let physical_key = keyboard::key::Physical::Code(physical);
    let location = keyboard::Location::Standard;
    Event::Keyboard(if pressed {
        keyboard::Event::KeyPressed {
            key: key.clone(),
            modified_key: key,
            physical_key,
            location,
            repeat: false,
            text: None,
            modifiers,
        }
    } else {
        keyboard::Event::KeyReleased {
            key: key.clone(),
            modified_key: key,
            physical_key,
            location,
            modifiers,
        }
    })
}

#[test]
fn cancelled_host_click_cannot_steal_template_keyboard_on_live_tree() {
    let mut p = ready(&[ROOT, "--lang", "ru"]);
    tab(&mut p, false);
    let original = p.session().state.focus.clone().unwrap();
    assert_eq!(original.keys, ["codex"]);
    let mut tree = Tree::empty();
    let bounds = full(&p).controls;
    let host = |id| {
        bounds
            .iter()
            .find(|(k, _, _)| *k == Id::from(id))
            .unwrap()
            .1
            .center()
    };
    let close = host("window-close");
    let language = host("preview-language");
    let blank = Point::new(460., 685.);
    for hit in [close, language] {
        for (down, point) in [(true, hit), (false, blank)] {
            let evt = if down {
                mouse::Event::ButtonPressed(mouse::Button::Left)
            } else {
                mouse::Event::ButtonReleased(mouse::Button::Left)
            };
            for m in live_event(&p, &mut tree, Event::Mouse(evt), Some(point)) {
                assert!(
                    matches!(m, Msg::Template(..)),
                    "unexpected host message {m:?}"
                );
                send(&mut p, m)
            }
        }
        let mods = keyboard::Modifiers::empty();
        for (name, code, down) in [
            (Named::ArrowRight, keyboard::key::Code::ArrowRight, true),
            (Named::Enter, keyboard::key::Code::Enter, true),
            (Named::Enter, keyboard::key::Code::Enter, false),
        ] {
            for m in live_event(&p, &mut tree, kb(name, code, down, mods), None) {
                assert!(
                    matches!(m, Msg::Template(..)),
                    "keyboard leaked to host: {m:?}"
                );
                send(&mut p, m)
            }
        }
        assert_eq!(p.lang, RU);
        assert_eq!(p.session().state.focus.as_ref(), Some(&original));
        for (modifiers, key) in [(mods, "claude"), (keyboard::Modifiers::SHIFT, "codex")] {
            let event = kb(Named::Tab, keyboard::key::Code::Tab, true, modifiers);
            let msgs = live_event(&p, &mut tree, event, None);
            assert!(matches!(
                msgs.as_slice(),
                [Msg::Template(_, UiMsg::Traverse(_))]
            ));
            for m in msgs {
                send(&mut p, m)
            }
            assert_eq!(p.session().state.focus.as_ref().unwrap().keys, [key]);
        }
    }
    assert_eq!(p.effects.len(), 2);
}

#[test]
fn fixture_and_window_choices_expose_distinct_labels_and_full_selection() {
    let dir = copy_reference();
    // Same head *and* tail; a prefix or middle ellipsis alone cannot identify
    // these declared entries.
    let names = ["identical-one-finish", "identical-two-finish"];
    let file = dir.path().join("plugin.toml");
    let manifest = std::fs::read_to_string(&file).unwrap().replace(
        "[ui]",
        &format!(
            "[ui]\nwindows = {{ {} = \"ui/one.xml\", {} = \"ui/two.xml\" }}",
            names[0], names[1]
        ),
    );
    std::fs::write(file, manifest).unwrap();
    for file in ["one", "two"] {
        std::fs::write(
            dir.path().join(format!("ui/{file}.xml")),
            r#"<window format="1" kind="window"><text text="Preview"/></window>"#,
        )
        .unwrap();
    }
    for name in names {
        std::fs::copy(
            dir.path().join("preview/default.json"),
            dir.path().join(format!("preview/{name}.json")),
        )
        .unwrap();
    }
    let mut p = ready(&[
        dir.path().to_str().unwrap(),
        "--fixture",
        names[0],
        "--window",
        names[1],
    ]);
    for (fixture, window) in [(names[0], names[1]), (names[1], names[0])] {
        send(&mut p, Msg::Fixture(fixture.into()));
        send(&mut p, Msg::Window(window.into()));
        // The entire selector uses the real sidebar and its laid-out labels,
        // not only the abbreviation generator.
        let frame = draw(p.controls(None), &p.theme, Size::new(415., 850.), true);
        assert!(
            frame.text.contains(&isolated(fixture, 255)),
            "{:?}",
            frame.text
        );
        assert!(
            frame.text.contains(&isolated(window, 255)),
            "{:?}",
            frame.text
        );
        // The two groups each contain the same pair; no abbreviated
        // alternative can be mistaken for its sibling in either group.
        let known = [
            "popup", "default", "empty", "long", "error", "stale", fixture, window,
        ]
        .map(|s| isolated(s, 255));
        let labels = frame
            .text
            .iter()
            .filter(|s| s.starts_with('\u{2068}') && !known.contains(s))
            .collect::<Vec<_>>();
        assert_eq!(labels.len(), 4, "{labels:?}");
        assert_eq!(
            labels
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len(),
            2,
            "{labels:?}"
        );
    }
}
#[test]
fn prepare_failure_has_matching_diagnostics_and_clears_on_recovery() {
    let dir = copy_reference();
    std::fs::write(
        dir.path().join("ui/popup.xml"),
        format!(
            r#"<window format="1" kind="popup" local='{{"selected":"claude"}}'
                local-types='{{"selected":"string"}}'><column>
                <text text="no partial output"/>
                {}
            </column></window>"#,
            r#"<text text-id="large"/>"#.repeat(300)
        ),
    )
    .unwrap();
    for (tag, text) in [
        ("en", "A".repeat(1024)),
        ("ru", "Короткая строка".to_owned()),
    ] {
        let path = dir.path().join(format!("languages/{tag}/main.ftl"));
        let src = std::fs::read_to_string(&path).unwrap();
        std::fs::write(path, format!("{src}\nlarge = {text}\n")).unwrap();
    }
    let mut p = ready(&[dir.path().to_str().unwrap(), "--lang", "en"]);
    assert!(matches!(p.rendered.as_deref(), Some(View::Ready(_))));
    assert!(p.reports.is_empty());
    let before = full(&p);
    assert!(
        before.observed.contains(&p.tr("ui-error-state")),
        "{:?}",
        before.observed
    );
    assert!(!before.observed.iter().any(|s| s == "no partial output"));
    assert!(
        before.observed.iter().any(|s| s.contains("ui-budget")
            && s.contains("ui/popup.xml")
            && s.contains(&p.tr("error-ui-budget"))),
        "{:?}",
        before.observed
    );
    assert!(!before.observed.contains(&p.tr("preview-clean")));
    let epoch = p.session().state.epoch().unwrap().clone();
    send(&mut p, Msg::Language(RU));
    assert_eq!(p.session().state.epoch(), Some(&epoch));
    let after = full(&p);
    assert!(after.observed.contains(&"Короткая строка".to_owned()));
    assert!(!after.observed.contains(&p.tr("ui-error-state")));
    assert!(!after.observed.iter().any(|s| s.contains("ui-budget")));
    assert!(after.observed.contains(&p.tr("preview-clean")));
}
