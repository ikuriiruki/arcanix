use super::*;
use crate::{
    i18n::PackSet,
    plugin_ui::{Epoch, Fixture, Scope, Snapshot, compile, read_package, render},
    theme::Library,
};
use iced::{
    Event, Point, Rectangle, Renderer, Size,
    advanced::{
        Layout, Shell, clipboard, layout, mouse,
        renderer::{Headless, Style},
        widget::{Id, Operation, Tree, operation::Focusable},
    },
    futures::FutureExt,
    keyboard::{self, Key, key::Named},
};
use serde_json::json;
use std::path::Path;

fn package(body: Option<&str>, ftl: &str) -> Package {
    let mut files = read_package(Path::new("plugins/agent-limits")).unwrap();
    if let Some(body) = body {
        let doc = format!(
            r#"<window format="1" kind="popup"
           local='{{"sort":"remaining","selected":"claude","flag":false,"num":2,"q":"abc"}}'
           local-types='{{"sort":"remaining|used","selected":"string","flag":"bool","num":"number","q":"string"}}'>
           {body}</window>"#
        );
        files.files.insert("ui/popup.xml".into(), doc.into_bytes());
    }
    files
        .files
        .get_mut("languages/en/main.ftl")
        .unwrap()
        .extend_from_slice(format!("\n{ftl}\n").as_bytes());
    let (pkg, reports) = compile(files);
    pkg.unwrap_or_else(|| panic!("{reports:?}"))
}
fn themes() -> [ArcanixTheme; 2] {
    ["arcanix", "arcanix-light"].map(|id| {
        ArcanixTheme::from_loaded(&Library::scan(&[]).0.load(id), Default::default()).unwrap()
    })
}
fn accepted(p: &Package, f: &Fixture, state: &mut WindowState) -> View {
    accepted_at(p, f, state, 1, 1)
}
fn accepted_at(
    p: &Package,
    f: &Fixture,
    state: &mut WindowState,
    generation: u64,
    revision: u64,
) -> View {
    let e = Epoch::new(&p.windows["popup"], generation, 42, revision);
    let view = render(
        p,
        "popup",
        &Scope {
            snapshot: &f.snapshot,
            local: &state.local,
            settings: &f.settings,
            theme: &f.tokens,
        },
    );
    assert!(!state.on_data(p, "popup", &view, e));
    view
}
fn cx<'a>(
    p: &'a Package,
    t: &'a ArcanixTheme,
    l: &'a Localiser,
    s: &'a WindowState,
    ui: &'a ViewState,
) -> Ctx<'a> {
    Ctx {
        theme: t,
        l,
        state: s,
        strings: &p.strings,
        images: &p.images,
        now: p.fixtures["default"].clock,
        ui,
    }
}
#[derive(Default)]
struct Capture {
    text: Vec<String>,
    controls: Vec<(Id, Rectangle, bool)>,
    messages: Vec<UiMsg>,
    height: f32,
    pixels: Vec<u8>,
}
impl Operation for Capture {
    fn traverse(&mut self, f: &mut dyn FnMut(&mut dyn Operation)) {
        f(self)
    }
    fn focusable(&mut self, id: Option<&Id>, b: Rectangle, s: &mut dyn Focusable) {
        self.controls.push((id.unwrap().clone(), b, s.is_focused()));
    }
    fn text(&mut self, _: Option<&Id>, _: Rectangle, s: &str) {
        self.text.push(s.to_owned());
    }
}
fn frame(v: &View, c: Ctx<'_>, tree: &mut Tree, events: &[(Event, Option<Point>)]) -> Capture {
    let mut r =
        <Renderer as Headless>::new(c.theme.font("body"), iced::Pixels(15.), Some("tiny-skia"))
            .now_or_never()
            .flatten()
            .unwrap();
    let mut el = panel(v, c, |m| m);
    tree.diff(&el);
    let w = el.as_widget_mut();
    let vp = Rectangle::with_size(Size::new(380., 1400.));
    let node = w.layout(tree, &r, &layout::Limits::new(Size::ZERO, vp.size()));
    let mut out = Capture {
        height: node.bounds().height,
        ..Default::default()
    };
    w.operate(tree, Layout::new(&node), &r, &mut out);
    if events.is_empty() {
        w.draw(
            tree,
            &mut r,
            c.theme,
            &Style {
                text_color: c.theme.c("text.primary"),
            },
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &vp,
        );
        out.pixels = Headless::screenshot(
            &mut r,
            Size::new(380, out.height.ceil() as u32),
            1.,
            c.theme.backdrop(),
        );
    }
    for (ev, point) in events {
        w.update(
            tree,
            ev,
            Layout::new(&node),
            point.map_or(mouse::Cursor::Unavailable, mouse::Cursor::Available),
            &r,
            &mut clipboard::Null,
            &mut Shell::new(&mut out.messages),
            &vp,
        );
    }
    out
}
fn pointer(down: bool, pt: Point) -> (Event, Option<Point>) {
    let left = mouse::Button::Left;
    (
        Event::Mouse(if down {
            mouse::Event::ButtonPressed(left)
        } else {
            mouse::Event::ButtonReleased(left)
        }),
        Some(pt),
    )
}
fn key(k: Named, down: bool, repeat: bool) -> (Event, Option<Point>) {
    let key = Key::Named(k);
    let physical_key = keyboard::key::Physical::Code(keyboard::key::Code::Enter);
    let location = keyboard::Location::Standard;
    let modifiers = keyboard::Modifiers::empty();
    (
        Event::Keyboard(if down {
            keyboard::Event::KeyPressed {
                key: key.clone(),
                modified_key: key,
                physical_key,
                location,
                modifiers,
                text: None,
                repeat,
            }
        } else {
            keyboard::Event::KeyReleased {
                key: key.clone(),
                modified_key: key,
                physical_key,
                location,
                modifiers,
            }
        }),
        None,
    )
}
fn dispatch(p: &Package, s: &mut WindowState, ui: &ViewState, msgs: Vec<UiMsg>) -> Vec<Effect> {
    let e = s.epoch().unwrap().clone();
    let f = &p.fixtures["default"];
    let cx = RunContext {
        epoch: &e,
        snapshot: &f.snapshot,
        settings: &f.settings,
        theme: &f.tokens,
        actions: &f.actions,
    };
    msgs.into_iter()
        .filter_map(|m| m.dispatch(s, p, &cx, ui).unwrap())
        .collect()
}

#[test]
fn view_builds_every_element() {
    let source = r#"<scroll><stack padding="m" gap="s"><column align="center"><row gap="m" fill="width">
      <text text="Test"/><spacer/><value number="12.5"/><badge text="B"/>
      <icon name="timer"/><image src="icons/codex.svg"/></row></column>
      <divider/><card><list>
        <meter label="label" caption="caption" amount="19"/><progress amount="88" level="warn"/>
        <time at="2026-12-13T12:25:00Z" text-id="limits-reset"/>
        <time at="2026-12-13T11:35:00Z" mode="ago"/>
        <time timer="future" mode="countdown"/><skeleton/>
        <detail tile="codex" title="C" reset="2026-12-13T13:00:00Z" amount="50" level="ok"/>
      </list></card>
      <button text="x" icon="cloud" on-click="local.flag = true"/><action text="y" variant="glow"/>
      <toggle bind-value="local.flag"/><checkbox value="true" text="yes"/>
      <segments values='["a","b"]' labels='["limits-week","limits-session"]' value="a"/>
      <select values='["remaining","used"]' labels='["limits-week","limits-session"]' bind-value="local.sort"/>
      <slider bind-value="local.num"/><input bind-value="local.q"/><input type="number" value="3"/>
    </stack></scroll>"#;
    for spec in registry::REGISTRY.iter().filter(|s| !s.reserved) {
        assert!(source.contains(&format!("<{}", spec.name)));
    }
    let p = package(Some(source), "");
    let ui = ViewState::new(&p.images);
    let mut s = WindowState::new(&p.windows["popup"]);
    let v = accepted(&p, &p.fixtures["default"], &mut s);
    assert!(matches!(v, View::Ready(_)), "{v:?}");
    let l = Localiser::new("en", &[], &PackSet::builtin());
    for t in themes() {
        let out = frame(&v, cx(&p, &t, &l, &s, &ui), &mut Tree::empty(), &[]);
        assert!(out.text.contains(&"Test".to_owned()), "{:?}", out.text);
        assert!(
            out.text
                .join("")
                .replace(['\u{2068}', '\u{2069}'], "")
                .contains("resets in 25 minutes")
        );
        assert!(!out.pixels.is_empty());
    }
}

#[test]
fn press_release_same_element() {
    let p = package(None, "");
    let ui = ViewState::new(&p.images);
    let l = Localiser::new("ru", &[], &PackSet::builtin());
    for t in themes() {
        let mut s = WindowState::new(&p.windows["popup"]);
        let v = accepted(&p, &p.fixtures["default"], &mut s);
        let mut tree = Tree::empty();
        let initial = frame(&v, cx(&p, &t, &l, &s, &ui), &mut tree, &[]);
        assert_eq!(initial.controls.len(), 5);
        let a = initial.controls[0].1.center();
        let b = initial.controls[1].1.center();
        let down = frame(&v, cx(&p, &t, &l, &s, &ui), &mut tree, &[pointer(true, a)]);
        assert!(matches!(
            &down.messages[..],
            [UiMsg::Press(_, Activation::Pointer)]
        ));
        assert!(dispatch(&p, &mut s, &ui, down.messages).is_empty());
        let bad = frame(&v, cx(&p, &t, &l, &s, &ui), &mut tree, &[pointer(false, b)]);
        assert!(dispatch(&p, &mut s, &ui, bad.messages).is_empty());
        let id = v.root().unwrap().children[0].children[0].id.clone();
        assert!(
            dispatch(
                &p,
                &mut s,
                &ui,
                vec![UiMsg::Release(id, Activation::Pointer)]
            )
            .is_empty()
        );
        assert_eq!(s.local["selected"], "claude");
        let good = frame(
            &v,
            cx(&p, &t, &l, &s, &ui),
            &mut tree,
            &[pointer(true, a), pointer(false, a)],
        );
        assert!(matches!(
            &good.messages[..],
            [
                UiMsg::Press(_, Activation::Pointer),
                UiMsg::Release(_, Activation::Pointer)
            ]
        ));
        assert_eq!(dispatch(&p, &mut s, &ui, good.messages).len(), 1);
        assert_eq!(s.local["selected"], "codex");
    }
}
#[test]
fn keyboard_repeat_cancel_and_keyed_focus() {
    let p = package(None, "");
    let ui = ViewState::new(&p.images);
    let l = Localiser::new("ru", &[], &PackSet::builtin());
    for t in themes() {
        let mut s = WindowState::new(&p.windows["popup"]);
        let f = &p.fixtures["default"];
        let v = accepted(&p, f, &mut s);
        let mut tree = Tree::empty();
        s.focus_next(false);
        let before = frame(&v, cx(&p, &t, &l, &s, &ui), &mut tree, &[]);
        assert!(before.controls[0].2);
        s.local["sort"] = json!("used");
        let v = accepted(&p, f, &mut s);
        let after = frame(&v, cx(&p, &t, &l, &s, &ui), &mut tree, &[]);
        assert!(after.controls[3].2);
        assert_eq!(after.controls[3].0, before.controls[0].0);
        let cancel = frame(
            &v,
            cx(&p, &t, &l, &s, &ui),
            &mut tree,
            &[
                key(Named::Space, true, false),
                key(Named::Space, true, true),
                (Event::Window(iced::window::Event::Unfocused), None),
                key(Named::Space, false, false),
            ],
        );
        assert_eq!(
            cancel
                .messages
                .iter()
                .filter(|m| matches!(m, UiMsg::Press(..)))
                .count(),
            1
        );
        assert!(dispatch(&p, &mut s, &ui, cancel.messages).is_empty());
        assert!(s.focus.is_none());
        s.focus_next(false);
        s.focus_next(false);
        let good = frame(
            &v,
            cx(&p, &t, &l, &s, &ui),
            &mut tree,
            &[
                key(Named::Enter, true, false),
                key(Named::Enter, true, true),
                key(Named::Enter, false, false),
            ],
        );
        assert_eq!(dispatch(&p, &mut s, &ui, good.messages).len(), 1);
        assert_eq!(s.local["selected"], "antigravity");
    }
}
#[test]
fn input_uses_the_bound_option_not_the_caption_or_index() {
    let p = package(None, "");
    let ui = ViewState::new(&p.images);
    let l = Localiser::new("ru", &[], &PackSet::builtin());
    for t in themes() {
        let mut s = WindowState::new(&p.windows["popup"]);
        let v = accepted(&p, &p.fixtures["default"], &mut s);
        let mut tree = Tree::empty();
        let b = frame(&v, cx(&p, &t, &l, &s, &ui), &mut tree, &[]).controls[4].1;
        let pt = Point::new(b.x + b.width * 0.75, b.center_y());
        let out = frame(
            &v,
            cx(&p, &t, &l, &s, &ui),
            &mut tree,
            &[pointer(true, pt), pointer(false, pt)],
        );
        assert!(
            out.messages
                .iter()
                .any(|m| matches!(m,UiMsg::Input(_,value) if value=="used"))
        );
        assert!(dispatch(&p, &mut s, &ui, out.messages).is_empty());
        assert_eq!(s.local["sort"], "used");
    }
}

#[test]
fn no_snapshot_shows_skeletons() {
    let p = package(None, "");
    let ui = ViewState::new(&p.images);
    let l = Localiser::new("ru", &[], &PackSet::builtin());
    let t = ArcanixTheme::default();
    let mut s = WindowState::new(&p.windows["popup"]);
    let mut f = p.fixtures["default"].clone();
    f.snapshot = Snapshot::Loading;
    let v = accepted(&p, &f, &mut s);
    let load = frame(&v, cx(&p, &t, &l, &s, &ui), &mut Tree::empty(), &[]);
    assert!(load.text.is_empty() && load.controls.is_empty() && load.height > 64.);
    let v = accepted(&p, &p.fixtures["error"], &mut s);
    let error = frame(&v, cx(&p, &t, &l, &s, &ui), &mut Tree::empty(), &[]);
    assert_eq!(error.text, [l.t("ui-error-state", &[])]);
    let v = accepted(&p, &p.fixtures["stale"], &mut s);
    let stale = frame(&v, cx(&p, &t, &l, &s, &ui), &mut Tree::empty(), &[]);
    assert!(stale.text.contains(&l.t("ui-stale-state", &[])));
    assert_eq!(stale.controls.len(), 5);
}
#[test]
fn final_fluent_overflow_discards_entire_view() {
    // All the expanded ids fit, but the strings themselves don't.
    let p = package(
        Some(&format!(
            r#"<column><text text="no partial output"/>{}</column>"#,
            r#"<text text-id="large"/>"#.repeat(300)
        )),
        &format!("large = {}", "A".repeat(1024)),
    );
    let ui = ViewState::new(&p.images);
    let mut s = WindowState::new(&p.windows["popup"]);
    let v = accepted(&p, &p.fixtures["default"], &mut s);
    assert!(matches!(v, View::Ready(_)));
    let l = Localiser::new("en", &[], &PackSet::builtin());
    let t = ArcanixTheme::default();
    let error = frame(&v, cx(&p, &t, &l, &s, &ui), &mut Tree::empty(), &[]);
    assert_eq!(error.text, [l.t("ui-error-state", &[])]);
}
#[test]
fn malformed_widget_arguments_fail_closed() {
    let p = package(None, "");
    let ui = ViewState::new(&p.images);
    let l = Localiser::new("en", &[], &PackSet::builtin());
    let t = ArcanixTheme::default();
    for (name, value) in [
        ("tile", json!("missing")),
        ("amount", json!(-1)),
        ("level", json!("surface.dialog")),
        ("values", json!([])),
    ] {
        let mut s = WindowState::new(&p.windows["popup"]);
        let mut v = accepted(&p, &p.fixtures["default"], &mut s);
        let View::Ready(root) = &mut v else { panic!() };
        let target = if name == "values" {
            &mut root.children[2]
        } else {
            &mut root.children[0].children[0]
        };
        target.props.insert(name, value);
        let error = frame(&v, cx(&p, &t, &l, &s, &ui), &mut Tree::empty(), &[]);
        assert_eq!(error.text, [l.t("ui-error-state", &[])]);
        assert!(error.controls.is_empty());
    }
}
#[test]
fn live_panel_layout_and_scoped_strings() {
    for &font in crate::theme::FONTS.iter() {
        iced::advanced::graphics::text::font_system()
            .write()
            .unwrap()
            .load_font(font.into());
    }
    let p = package(None, "");
    let ui = ViewState::new(&p.images);
    for t in themes() {
        for lang in ["ru", "en", "en-XA"] {
            let l = Localiser::new(lang, &[], &PackSet::builtin());
            for fixture in ["default", "long"] {
                let mut s = WindowState::new(&p.windows["popup"]);
                let v = accepted(&p, &p.fixtures[fixture], &mut s);
                let out = frame(&v, cx(&p, &t, &l, &s, &ui), &mut Tree::empty(), &[]);
                assert_eq!(out.controls.len(), 5);
                assert!(
                    out.controls
                        .iter()
                        .all(|(_, b, _)| b.width == 348. && b.x == 16.)
                );
                assert_eq!(out.controls[0].1.y, 16.);
                assert!(
                    (out.controls[4].1.y + out.controls[4].1.height + 16. - out.height).abs()
                        < 0.01
                );
                let visible = out.text.concat().replace(['\u{2068}', '\u{2069}'], "");
                if lang == "en" {
                    assert!(visible.contains("5h · resets in 25 minutes"), "{visible}")
                }
                if lang == "ru" {
                    assert!(visible.contains("ч · сброс через 25 мин"), "{visible}")
                }
                if lang == "en-XA" {
                    assert!(visible.contains("[!!Remaining"));
                    // Bidi-isolated pseudo durations need two lines, not a
                    // single line leaking into the neighbouring title.
                    let time_height = out.controls[1].1.height;
                    assert!(time_height > 38. && time_height < 56., "{time_height}");
                }
                if std::env::var_os("ARCANIX_TEST_CAPTURE").is_some() {
                    let style = if t.light() { "light" } else { "dark" };
                    let bytes =
                        ::image::RgbaImage::from_raw(380, out.height.ceil() as u32, out.pixels)
                            .unwrap();
                    bytes
                        .save(format!(
                            "target/test/arcanix-plugin-{style}-{lang}-{fixture}.png"
                        ))
                        .unwrap();
                }
            }
        }
    }
}

#[test]
fn control_change_sees_edit_but_grants_no_effect() {
    let p = package(
        Some(
            r#"<input bind-value="local.q" on-input="local.selected = local.q; action('load-details','codex')"/>"#,
        ),
        "",
    );
    let ui = ViewState::new(&p.images);
    let mut s = WindowState::new(&p.windows["popup"]);
    let v = accepted(&p, &p.fixtures["default"], &mut s);
    let id = v.root().unwrap().id.clone();
    assert!(dispatch(&p, &mut s, &ui, vec![UiMsg::Input(id, json!("updated"))]).is_empty());
    assert_eq!(s.local["q"], "updated");
    assert_eq!(s.local["selected"], "updated");
}

#[test]
fn bad_change_rolls_back_binding_and_foreign_input_is_ignored() {
    let body = r#"<toggle bind-value="local.flag" on-change="local.sort = 'bad'"/>"#;
    let p = package(Some(body), "");
    let ui = ViewState::new(&p.images);
    let other = package(Some(body), "");
    let mut s = WindowState::new(&p.windows["popup"]);
    let f = &p.fixtures["default"];
    let v = accepted(&p, f, &mut s);
    let id = v.root().unwrap().id.clone();
    let msg = UiMsg::Input(id, json!(true));
    let epoch = s.epoch().unwrap().clone();
    let cx = RunContext {
        epoch: &epoch,
        snapshot: &f.snapshot,
        settings: &f.settings,
        theme: &f.tokens,
        actions: &f.actions,
    };
    let before = s.local.clone();
    assert!(
        msg.clone()
            .dispatch(&mut s, &other, &cx, &ui)
            .unwrap()
            .is_none()
    );
    assert_eq!(s.local, before);
    assert!(msg.dispatch(&mut s, &p, &cx, &ui).is_err());
    assert_eq!(s.local, before);
}

#[test]
fn one_raster_handle_for_id_and_literal_path() {
    let mut p = package(
        Some(r#"<column><image src="codex"/><image src="icons/codex.svg"/></column>"#),
        "",
    );
    let mut buf = std::io::Cursor::new(Vec::new());
    ::image::RgbaImage::new(4, 4)
        .write_to(&mut buf, ::image::ImageFormat::Png)
        .unwrap();
    p.images
        .register("icons/mark.png", Some("mark"), buf.into_inner())
        .unwrap();
    let ui = ViewState::new(&p.images);
    let mut s = WindowState::new(&p.windows["popup"]);
    let mut v = accepted(&p, &p.fixtures["default"], &mut s);
    let View::Ready(root) = &mut v else { panic!() };
    root.children[0].props.insert("src", json!("mark"));
    root.children[1]
        .props
        .insert("src", json!("icons/mark.png"));
    let t = ArcanixTheme::default();
    let l = Localiser::new("ru", &[], &PackSet::builtin());
    let (a, _) = prepare::resolve(v.root().unwrap(), &v, cx(&p, &t, &l, &s, &ui)).unwrap();
    let (Some(Art::Raster(one)), Some(Art::Raster(two))) = (&a.children[0].art, &a.children[1].art)
    else {
        panic!()
    };
    let other = ui.other_window();
    let (b, _) = prepare::resolve(v.root().unwrap(), &v, cx(&p, &t, &l, &s, &other)).unwrap();
    let Some(Art::Raster(second_pass)) = &b.children[0].art else {
        panic!()
    };
    assert_eq!(one.id(), second_pass.id());
    assert_eq!(one.id(), two.id());
    assert!(
        !frame(&v, cx(&p, &t, &l, &s, &ui), &mut Tree::empty(), &[])
            .pixels
            .is_empty()
    );
}

#[test]
fn old_pointer_up_after_epoch_escape_and_cursor_exit_is_inert() {
    // A non-gesture control would commit without a model token, so a stale
    // DS release cannot be considered harmless here.
    let p = package(Some(r#"<toggle bind-value="local.flag"/>"#), "");
    let l = Localiser::new("ru", &[], &PackSet::builtin());
    for t in themes() {
        let mut s = WindowState::new(&p.windows["popup"]);
        let ui = ViewState::new(&p.images);
        let f = &p.fixtures["default"];
        let mut v = accepted(&p, f, &mut s);
        let mut tree = Tree::empty();
        let pt = frame(&v, cx(&p, &t, &l, &s, &ui), &mut tree, &[]).controls[0]
            .1
            .center();
        for cancel in [
            None,
            Some(key(Named::Escape, true, false).0),
            Some(Event::Mouse(mouse::Event::CursorLeft)),
        ] {
            let press = frame(&v, cx(&p, &t, &l, &s, &ui), &mut tree, &[pointer(true, pt)]);
            assert!(dispatch(&p, &mut s, &ui, press.messages).is_empty());
            if let Some(cancel) = cancel {
                let cancel = frame(&v, cx(&p, &t, &l, &s, &ui), &mut tree, &[(cancel, None)]);
                // Process actual event cancellation; do not rebuild Tree.
                assert!(dispatch(&p, &mut s, &ui, cancel.messages).is_empty());
            } else {
                v = accepted_at(&p, f, &mut s, 2, 2);
            }
            let up = frame(
                &v,
                cx(&p, &t, &l, &s, &ui),
                &mut tree,
                &[pointer(false, pt)],
            );
            assert!(
                !up.messages
                    .iter()
                    .any(|m| matches!(m, UiMsg::Input(..) | UiMsg::Release(..)))
            );
            assert!(dispatch(&p, &mut s, &ui, up.messages).is_empty());
            assert_eq!(s.local["flag"], false);
        }
        let click = frame(
            &v,
            cx(&p, &t, &l, &s, &ui),
            &mut tree,
            &[pointer(true, pt), pointer(false, pt)],
        );
        assert!(dispatch(&p, &mut s, &ui, click.messages).is_empty());
        assert_eq!(s.local["flag"], true);
    }
}

#[test]
fn pending_slider_release_ends_drag_but_local_redraw_does_not() {
    let p = package(Some(r#"<slider bind-value="local.num"/>"#), "");
    let l = Localiser::new("ru", &[], &PackSet::builtin());
    for t in themes() {
        let mut s = WindowState::new(&p.windows["popup"]);
        let ui = ViewState::new(&p.images);
        let f = &p.fixtures["default"];
        let old = accepted_at(&p, f, &mut s, 1, 1);
        let mut tree = Tree::empty();
        let b = frame(&old, cx(&p, &t, &l, &s, &ui), &mut tree, &[]).controls[0].1;
        let pt = |fraction| Point::new(b.x + b.width * fraction, b.center_y());
        let move_to = |fraction| {
            (
                Event::Mouse(mouse::Event::CursorMoved {
                    position: pt(fraction),
                }),
                Some(pt(fraction)),
            )
        };
        let down = frame(
            &old,
            cx(&p, &t, &l, &s, &ui),
            &mut tree,
            &[pointer(true, pt(0.3))],
        );
        assert!(dispatch(&p, &mut s, &ui, down.messages).is_empty());
        let first = s.local["num"].clone();
        assert_ne!(first, json!(2));
        let id = &old.root().unwrap().id;
        assert!(!s.interactive(id));
        let ready = accepted_at(&p, f, &mut s, 2, 1); // same snapshot, only locals changed
        let drag = frame(&ready, cx(&p, &t, &l, &s, &ui), &mut tree, &[move_to(0.6)]);
        assert!(drag.messages.iter().any(|m| matches!(m, UiMsg::Input(..))));
        assert!(dispatch(&p, &mut s, &ui, drag.messages).is_empty());
        let second = s.local["num"].clone();
        assert_ne!(first, second);
        assert!(!s.interactive(id));
        let released = frame(
            &ready,
            cx(&p, &t, &l, &s, &ui),
            &mut tree,
            &[pointer(false, pt(0.6))],
        );
        assert!(released.controls.is_empty());
        assert!(dispatch(&p, &mut s, &ui, released.messages).is_empty());
        let ready = accepted_at(&p, f, &mut s, 3, 1);
        let hover = frame(&ready, cx(&p, &t, &l, &s, &ui), &mut tree, &[move_to(0.9)]);
        assert!(hover.messages.is_empty());
        assert_eq!(s.local["num"], second);
    }
}

fn character(c: char) -> (Event, Option<Point>) {
    let (mut event, point) = key(Named::Enter, true, false);
    if let Event::Keyboard(keyboard::Event::KeyPressed {
        key,
        modified_key,
        text,
        ..
    }) = &mut event
    {
        let ch = c.to_string();
        *key = Key::Character(ch.clone().into());
        *modified_key = key.clone();
        *text = Some(ch.into());
    }
    (event, point)
}

#[test]
fn numeric_drafts_survive_real_text_events_and_rebuilds() {
    let p = package(Some(r#"<input type="number" bind-value="local.num"/>"#), "");
    let l = Localiser::new("en", &[], &PackSet::builtin());
    for t in themes() {
        let ui = ViewState::new(&p.images);
        let mut s = WindowState::new(&p.windows["popup"]);
        let f = &p.fixtures["default"];
        let mut v = accepted_at(&p, f, &mut s, 1, 1);
        let mut tree = Tree::empty();
        s.focus_next(false);
        for (i, (event, draft, number)) in [
            (key(Named::Backspace, true, false), "", 2.),
            (character('-'), "-", 2.),
            (character('2'), "-2", -2.),
            (character('.'), "-2.", -2.),
            (character('5'), "-2.5", -2.5),
        ]
        .into_iter()
        .enumerate()
        {
            let out = frame(&v, cx(&p, &t, &l, &s, &ui), &mut tree, &[event]);
            assert!(
                matches!(&out.messages[..],[UiMsg::Numeric(_,text)] if text==draft),
                "{:?}",
                out.messages
            );
            assert!(dispatch(&p, &mut s, &ui, out.messages).is_empty());
            assert_eq!(s.local["num"].as_f64(), Some(number));
            v = accepted_at(&p, f, &mut s, 2 + i as u64, 1);
            let (prepared, _) =
                prepare::resolve(v.root().unwrap(), &v, cx(&p, &t, &l, &s, &ui)).unwrap();
            assert_eq!(prepared.text, draft);
        }
        let id = v.root().unwrap().id.clone();
        assert!(dispatch(&p, &mut s, &ui, vec![UiMsg::Numeric(id, "1e9999".into())]).is_empty());
        assert_eq!(s.local["num"].as_f64(), Some(-2.5));
        assert!(dispatch(&p, &mut s, &ui, vec![UiMsg::Blur]).is_empty());
        let (prepared, _) =
            prepare::resolve(v.root().unwrap(), &v, cx(&p, &t, &l, &s, &ui)).unwrap();
        assert_eq!(prepared.text, "-2.5");
    }
}
