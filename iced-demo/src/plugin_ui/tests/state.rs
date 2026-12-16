use super::{Settings, compiler::builders::*, *};
use crate::theme::DiagKind::*;
use serde_json::Value;

#[cfg(test)]
mod cases {
    use super::*;
    pub fn reference() -> Package {
        valid(read_package(Path::new("plugins/agent-limits")).unwrap())
    }

    pub fn custom(body: &str) -> Package {
        let mut files = read_package(Path::new("plugins/agent-limits")).unwrap();
        files
            .manifest
            .ui
            .windows
            .insert("extra".into(), "ui/extra.xml".into());
        source(
            &mut files,
            "ui/extra.xml",
            r#"<window format="1" kind="window"><button text="x" on-click="open('extra')"/></window>"#,
        );
        source(
            &mut files,
            "ui/popup.xml",
            &format!(
                r#"<window format="1" kind="popup"
              local='{{"sort":"remaining","selected":"claude","other":"claude","level":1,"flag":false}}'
              local-types='{{"sort":"remaining|used","selected":"string","other":"string","level":"number","flag":"bool"}}'>
              {body}</window>"#
            ),
        );
        valid(files)
    }

    pub fn button(code: &str) -> Package {
        custom(&format!(r#"<button text="x" on-click="{code}"/>"#))
    }

    pub fn epoch(p: &Package, revision: u64) -> Epoch {
        Epoch::new(&p.windows["popup"], 1, 42, revision)
    }

    pub fn cx<'a>(f: &'a Fixture, e: &'a Epoch) -> RunContext<'a> {
        RunContext {
            epoch: e,
            snapshot: &f.snapshot,
            settings: &f.settings,
            theme: &f.tokens,
            actions: &f.actions,
        }
    }

    pub fn show(p: &Package, f: &Fixture, s: &WindowState) -> View {
        let view = render(
            p,
            "popup",
            &Scope {
                snapshot: &f.snapshot,
                local: &s.local,
                settings: &f.settings,
                theme: &f.tokens,
            },
        );
        assert!(matches!(view, View::Ready(_) | View::Stale(_)), "{view:?}");
        view
    }

    pub fn ready(p: &Package) -> (WindowState, View, Epoch) {
        let mut s = WindowState::new(&p.windows["popup"]);
        let e = epoch(p, 1);
        let v = show(p, &p.fixtures["default"], &s);
        assert!(!s.on_data(p, "popup", &v, e.clone()));
        (s, v, e)
    }

    pub fn row<'a>(v: &'a View, name: &str) -> &'a HandlerRef {
        let rows = &v.root().unwrap().children[0].children;
        &rows
            .iter()
            .find(|r| r.key.as_deref() == Some(name))
            .unwrap()
            .events[0]
            .1
    }

    pub fn click(s: &mut WindowState, h: &HandlerRef, e: &Epoch) -> Gesture {
        assert!(s.press(&h.element, e, Activation::Pointer, false));
        s.release(&h.element, e, Activation::Pointer).unwrap()
    }

    pub fn data(f: &mut Fixture) -> &mut Value {
        let Snapshot::Ready(value) = &mut f.snapshot else {
            panic!()
        };
        value
    }

    pub fn without(p: &Package, removed: &[&str]) -> Fixture {
        let mut f = p.fixtures["default"].clone();
        data(&mut f)["accounts"]
            .as_array_mut()
            .unwrap()
            .retain(|a| !removed.contains(&a["id"].as_str().unwrap()));
        f
    }
}
use cases::*;

#[test]
fn handler_rolls_back() {
    for code in [
        "local.selected = 'codex'; local.sort = 'bogus'; action('load-details', local.selected)",
        "local.selected = 'codex'; local.sort = none",
        "local.selected = 'codex'; local.sort = data.missing",
    ] {
        let p = button(code);
        let (mut s, v, e) = ready(&p);
        let h = &v.root().unwrap().events[0].1;
        let g = click(&mut s, h, &e);
        let before = s.local.clone();
        let err = s
            .run(&p, h, Some(g), &cx(&p.fixtures["default"], &e))
            .unwrap_err();
        assert_eq!(s.local, before);
        assert_eq!(err.file, "ui/popup.xml");
        assert!(err.range.is_some());
        assert!(matches!(err.diag.kind, UiLocalType | UiExprUndefined));
    }
}

#[test]
fn effect_needs_gesture() {
    let p = reference();
    let (mut s, v, e) = ready(&p);
    let h = row(&v, "codex");
    let cx = cx(&p.fixtures["default"], &e);
    assert_eq!(s.run(&p, h, None, &cx).unwrap(), None);
    assert_eq!(s.local["selected"], "codex");
    let fresh = show(&p, &p.fixtures["default"], &s);
    assert!(!s.on_data(&p, "popup", &fresh, e.clone()));
    let h = row(&fresh, "claude");
    let g = click(&mut s, h, &e);
    assert_eq!(
        s.run(&p, h, Some(g), &cx).unwrap(),
        Some(Effect::Action {
            id: "load-details".into(),
            args: vec![json!("claude")],
            row: Some("claude".into()),
            revision: 1
        })
    );
    assert_eq!(s.local["selected"], "claude");
    assert!(s.release(&h.element, &e, Activation::Pointer).is_none());
}

#[test]
fn selection_follows_key() {
    let p = reference();
    let (mut s, before, e) = ready(&p);
    let selected = &row(&before, "claude").element;
    assert!(s.set_focus(selected, &e));
    let numeric = s.iced_key(selected).unwrap();
    s.local["sort"] = json!("used");
    let reversed = show(&p, &p.fixtures["default"], &s);
    let e = epoch(&p, 2);
    assert!(!s.on_data(&p, "popup", &reversed, e.clone()));
    assert_eq!(s.focus.as_ref(), Some(selected));
    assert_eq!(s.iced_key(selected), Some(numeric));
    assert_eq!(s.local["selected"], "claude");
    s.local["sort"] = json!("remaining");
    assert!(!s.on_data(&p, "popup", &before, epoch(&p, 3)));
    let f = without(&p, &["claude"]);
    let view = show(&p, &f, &s);
    let e = epoch(&p, 4);
    assert!(s.on_data(&p, "popup", &view, e.clone()));
    assert_eq!(s.local["selected"], "antigravity");
    assert_eq!(s.local["sort"], "remaining");
    assert_eq!(s.focus, None);
    assert_eq!(s.iced_key(selected), None);
    let refreshed = show(&p, &f, &s);
    assert!(!s.on_data(&p, "popup", &refreshed, e));
    assert_eq!(
        refreshed.root().unwrap().children[0].children[1].props["selected"],
        true
    );
}

#[test]
fn stale_row_no_effect() {
    let p = reference();
    let (mut s, before, e) = ready(&p);
    let h = row(&before, "codex");
    let grant = click(&mut s, h, &e);
    let f = without(&p, &["codex"]);
    let v = show(&p, &f, &s);
    let e = epoch(&p, 2);
    assert!(!s.on_data(&p, "popup", &v, e.clone()));
    assert_eq!(s.run(&p, h, Some(grant), &cx(&f, &e)).unwrap(), None);
    assert_eq!(s.run(&p, h, None, &cx(&f, &e)).unwrap(), None);
    assert_eq!(s.local["selected"], "claude");
}

#[test]
fn matching_press_only_and_no_replay() {
    let p = reference();
    let (mut s, v, e) = ready(&p);
    let a = row(&v, "codex");
    let b = row(&v, "antigravity");
    let id = &a.element;
    let cx = cx(&p.fixtures["default"], &e);
    assert!(s.release(id, &e, Activation::Pointer).is_none());
    assert!(s.press(id, &e, Activation::Pointer, false));
    assert!(s.release(&b.element, &e, Activation::Pointer).is_none());
    assert!(s.release(id, &e, Activation::Pointer).is_none());
    for stale in [
        epoch(&p, 0),
        Epoch::new(&p.windows["popup"], 2, 42, 1),
        Epoch::new(&p.windows["popup"], 1, 43, 1),
    ] {
        assert!(s.press(id, &e, Activation::Pointer, false));
        assert!(s.release(id, &stale, Activation::Pointer).is_none());
        assert!(!s.press(id, &stale, Activation::Pointer, false));
    }
    assert!(s.press(id, &e, Activation::Pointer, false));
    s.cancel();
    assert!(s.release(id, &e, Activation::Pointer).is_none());
    assert!(s.press(id, &e, Activation::Pointer, false));
    s.blur();
    assert!(s.release(id, &e, Activation::Pointer).is_none());
    assert!(!s.press(id, &e, Activation::Enter, false)); // no keyboard focus
    assert!(s.set_focus(id, &e));
    assert!(!s.press(id, &e, Activation::Enter, true));
    assert!(s.release(id, &e, Activation::Enter).is_none());
    assert!(s.press(id, &e, Activation::Enter, false));
    assert!(s.release(id, &e, Activation::Space).is_none());
    assert!(s.press(id, &e, Activation::Space, false));
    assert!(!s.press(id, &e, Activation::Space, true));
    let g = s.release(id, &e, Activation::Space).unwrap();
    assert!(s.release(id, &e, Activation::Space).is_none());
    assert_eq!(s.run(&p, b, Some(g), &cx).unwrap(), None);
    let mut wrong = a.clone();
    wrong.handler_id += 1;
    let g = click(&mut s, a, &e);
    assert_eq!(s.run(&p, &wrong, Some(g), &cx).unwrap(), None);
    let mut wrong = a.clone();
    wrong.event = "change";
    let g = click(&mut s, a, &e);
    assert_eq!(s.run(&p, &wrong, Some(g), &cx).unwrap(), None);
    assert_eq!(s.local["selected"], "claude");
    let cancelled = click(&mut s, a, &e);
    s.cancel();
    assert_eq!(s.run(&p, a, Some(cancelled), &cx).unwrap(), None);
    let superseded = click(&mut s, a, &e);
    let _next = click(&mut s, b, &e);
    assert_eq!(s.run(&p, a, Some(superseded), &cx).unwrap(), None);
    assert_eq!(s.local["selected"], "claude");
    assert!(s.set_focus(id, &e));
    assert!(s.press(id, &e, Activation::Enter, false));
    let g = s.release(id, &e, Activation::Enter).unwrap();
    assert!(s.run(&p, a, Some(g), &cx).unwrap().is_some());
}

#[test]
fn grants_are_window_package_and_render_specific() {
    let p = reference();
    let p2 = reference();
    let (mut s, v, e) = ready(&p);
    let h = row(&v, "codex");
    let f = &p.fixtures["default"];
    let mut other = WindowState::new(&p.windows["popup"]);
    let other_e = Epoch::new(&p.windows["popup"], 1, 43, 1);
    other.on_data(&p, "popup", &v, other_e.clone());
    let g = click(&mut s, h, &e);
    let _other = click(&mut other, h, &other_e);
    assert_eq!(other.run(&p, h, Some(g), &cx(f, &other_e)).unwrap(), None);
    assert_eq!(other.local["selected"], "claude");
    let g = click(&mut s, h, &e);
    assert_eq!(s.run(&p2, h, Some(g), &cx(f, &e)).unwrap(), None);
    let g = click(&mut s, h, &e);
    assert_eq!(s.run(&p, h, Some(g), &cx(f, &other_e)).unwrap(), None);
    let g = click(&mut s, h, &e);
    let fresh = show(&p, f, &s);
    s.on_data(&p, "popup", &fresh, e.clone());
    let current = row(&fresh, "codex");
    assert_eq!(s.run(&p, current, Some(g), &cx(f, &e)).unwrap(), None);
    assert_eq!(s.run(&p, h, None, &cx(f, &e)).unwrap(), None);
    let g = click(&mut s, current, &e);
    assert_eq!(s.run(&p, h, Some(g), &cx(f, &e)).unwrap(), None);
    assert_eq!(s.local["selected"], "claude");
    let other_v = show(&p2, &p2.fixtures["default"], &s);
    s.on_data(&p, "popup", &other_v, epoch(&p, 2));
    assert!(!s.press(&h.element, &epoch(&p, 2), Activation::Pointer, false));
}

#[test]
fn ordered_assignments_use_current_roots_and_no_secrets() {
    let p = button(
        "local.flag = settings.has('token'); local.selected = settings.display; local.sort = local.selected; local.other = theme.mode; action('load-details', local.sort)",
    );
    let (mut s, v, e) = ready(&p);
    let mut f = p.fixtures["default"].clone();
    f.settings = Settings::validate(
        &p.manifest.fields,
        [("display".into(), json!("used"))].into_iter().collect(),
        [("token".into(), true)].into(),
    )
    .unwrap();
    f.tokens = json!({"mode":"light"});
    let h = &v.root().unwrap().events[0].1;
    let g = click(&mut s, h, &e);
    let effect = s.run(&p, h, Some(g), &cx(&f, &e)).unwrap();
    assert_eq!(
        s.local,
        json!({"flag":true,"selected":"used","sort":"used","other":"light","level":1})
    );
    assert_eq!(
        effect,
        Some(Effect::Action {
            id: "load-details".into(),
            args: vec![json!("used")],
            row: None,
            revision: 1
        })
    );
    assert!(f.settings.get("token").is_none());
}

#[test]
fn bad_effect_rolls_back() {
    for (code, kind) in [
        ("action('undeclared')", UiActionUnavailable),
        ("action('load-details')", UiActionArgs),
        ("action('load-details', local.level)", UiActionArgs),
        ("action('load-details', data.missing)", UiExprUndefined),
    ] {
        let p = button(&format!("local.selected = 'codex'; {code}"));
        let (mut s, v, e) = ready(&p);
        let h = &v.root().unwrap().events[0].1;
        let g = click(&mut s, h, &e);
        let err = s
            .run(&p, h, Some(g), &cx(&p.fixtures["default"], &e))
            .unwrap_err();
        assert_eq!(err.diag.kind, kind);
        assert!(err.range.is_some());
        assert_eq!(s.local["selected"], "claude");
    }
    let mut p = button("local.selected = 'codex'; open('extra')");
    let (mut s, v, e) = ready(&p);
    let h = &v.root().unwrap().events[0].1;
    let g = click(&mut s, h, &e);
    p.manifest.ui.windows.clear();
    let err = s
        .run(&p, h, Some(g), &cx(&p.fixtures["default"], &e))
        .unwrap_err();
    assert_eq!(err.diag.kind, UiOpenTarget);
    assert_eq!(s.local["selected"], "claude");
    p.manifest
        .ui
        .windows
        .insert("extra".into(), "ui/extra.xml".into());
    let g = click(&mut s, h, &e);
    assert_eq!(
        s.run(&p, h, Some(g), &cx(&p.fixtures["default"], &e))
            .unwrap(),
        Some(Effect::Open {
            window: "extra".into()
        })
    );
}

#[test]
fn next_surviving_key_else_none() {
    let p = custom(
        r#"<list><account-row for="a in data.accounts" key="a.id" prop-account="a"/></list>"#,
    );
    for (removed, next) in [
        (&["claude", "antigravity"][..], json!("copilot")),
        (&["claude", "antigravity", "copilot"], Value::Null),
        (&["claude", "antigravity", "copilot", "codex"], Value::Null),
    ] {
        let (mut s, _, _) = ready(&p);
        let f = without(&p, removed);
        let v = show(&p, &f, &s);
        assert!(s.on_data(&p, "popup", &v, epoch(&p, 2)));
        assert_eq!(s.local["selected"], next);
        assert_eq!(s.local["other"], "claude");
    }
}

#[test]
fn nested_rows_keep_full_chain_and_current_capture() {
    let p = custom(
        r#"<column><list for="g in data.groups" key="g.id">
        <button for="r in g.items" key="r.id" text="x" on-click="local.other = g.id; action('load-details', r.name)"/>
        </list></column>"#,
    );
    let mut f = p.fixtures["default"].clone();
    data(&mut f)["groups"] = json!([
        {"id":"a","items":[{"id":"x","name":"old"}]},
        {"id":"b","items":[{"id":"x","name":"b"}]}
    ]);
    let mut s = WindowState::new(&p.windows["popup"]);
    let v = show(&p, &f, &s);
    let e = epoch(&p, 1);
    s.on_data(&p, "popup", &v, e.clone());
    let lists = &v.root().unwrap().children;
    let a = &lists[0].children[0].events[0].1;
    let b = &lists[1].children[0].events[0].1;
    let key = s.iced_key(&a.element).unwrap();
    assert_ne!(s.iced_key(&b.element), Some(key));
    assert!(s.set_focus(&a.element, &e));
    assert!(s.press(&a.element, &e, Activation::Pointer, false));
    assert!(s.release(&b.element, &e, Activation::Pointer).is_none());
    data(&mut f)["groups"].as_array_mut().unwrap().reverse();
    data(&mut f)["groups"][1]["items"][0]["name"] = json!("fresh");
    let v2 = show(&p, &f, &s);
    let e2 = epoch(&p, 2);
    s.on_data(&p, "popup", &v2, e2.clone());
    assert_eq!(s.focus.as_ref(), Some(&a.element));
    assert_eq!(s.iced_key(&a.element), Some(key));
    let now = s.handler(&a.element).unwrap();
    let grant = click(&mut s, &now, &e2);
    assert_eq!(
        s.run(&p, &now, Some(grant), &cx(&f, &e2)).unwrap(),
        Some(Effect::Action {
            id: "load-details".into(),
            args: vec![json!("fresh")],
            row: Some("x".into()),
            revision: 2
        })
    );
    assert_eq!(s.local["other"], "a");
}

#[test]
fn input_is_typed_scoped_and_never_arms() {
    let p = custom(
        r#"<column>
        <button text="x" enabled="false" on-click="local.flag = true"/>
        <toggle enabled="false" bind-value="local.flag"/>
        <slider min="1" max="4" bind-value="local.level" on-change="action('load-details','x')"/>
        <segments bind-value="local.sort" values='["remaining","used"]' labels='["limits-sort-remaining","limits-sort-used"]'/>
        </column>"#,
    );
    let (mut s, v, e) = ready(&p);
    let nodes = &v.root().unwrap().children;
    let (button, toggle, slider, segments) = (&nodes[0], &nodes[1], &nodes[2], &nodes[3]);
    assert!(!s.press(&button.id, &e, Activation::Pointer, false));
    assert!(!s.press(&slider.id, &e, Activation::Pointer, false));
    assert!(s.input(&toggle.id, json!(true), &e).is_err());
    assert_eq!(
        s.run(
            &p,
            &button.events[0].1,
            None,
            &cx(&p.fixtures["default"], &e)
        )
        .unwrap(),
        None
    );
    assert_eq!(s.local["flag"], false);
    s.focus_next(false);
    assert_eq!(s.focus.as_ref(), Some(&slider.id));
    s.focus_next(true);
    assert_eq!(s.focus.as_ref(), Some(&segments.id));
    for v in [json!(5), json!("2"), Value::Null] {
        assert!(s.input(&slider.id, v, &e).is_err());
    }
    assert!(s.input(&slider.id, json!(2), &epoch(&p, 0)).is_err());
    assert_eq!(s.local["level"], 1);
    assert!(
        s.input(&segments.id, json!("limits-sort-used"), &e)
            .is_err()
    );
    assert!(s.input(&segments.id, json!(1), &e).is_err());
    s.input(&segments.id, json!("used"), &e).unwrap();
    assert_eq!(s.local["sort"], "used");
    let v2 = show(&p, &p.fixtures["default"], &s);
    s.on_data(&p, "popup", &v2, e.clone());
    s.input(&slider.id, json!(2), &e).unwrap();
    assert_eq!(s.local["level"], 2);
    assert!(s.release(&slider.id, &e, Activation::Pointer).is_none());
}

#[test]
fn handler_uses_one_budget_for_all_assignments() {
    let code = "local.level = data.rows | sort('id') | length; ".repeat(24);
    let p = button(&format!("{code}action('load-details','x')"));
    let (mut s, v, e) = ready(&p);
    let h = &v.root().unwrap().events[0].1;
    let g = click(&mut s, h, &e);
    let mut f = p.fixtures["default"].clone();
    data(&mut f)["rows"] = json!((0..1000).rev().map(|i| json!({"id":i})).collect::<Vec<_>>());
    let err = s.run(&p, h, Some(g), &cx(&f, &e)).unwrap_err();
    assert_eq!(err.diag.kind, UiBudget);
    assert_eq!(s.local["level"], 1);
}

#[test]
fn data_gap_is_not_removal_or_permission() {
    let p = reference();
    let (mut s, v, e) = ready(&p);
    let h = row(&v, "codex");
    let g = click(&mut s, h, &e);
    for snapshot in [Snapshot::Loading, Snapshot::Error] {
        let f = &p.fixtures["default"];
        let gap = render(
            &p,
            "popup",
            &Scope {
                snapshot: &snapshot,
                local: &s.local,
                settings: &f.settings,
                theme: &f.tokens,
            },
        );
        s.on_data(&p, "popup", &gap, epoch(&p, 2));
        assert_eq!(s.local["selected"], "claude");
        assert!(s.handler(&h.element).is_none());
        assert!(!s.press(&h.element, &epoch(&p, 2), Activation::Pointer, false));
    }
    let f = without(&p, &["claude"]);
    let next = show(&p, &f, &s);
    assert!(s.on_data(&p, "popup", &next, epoch(&p, 3)));
    assert_eq!(s.local["selected"], "antigravity");
    assert_eq!(s.run(&p, h, Some(g), &cx(&f, &e)).unwrap(), None);
    s.on_data(&p, "popup", &v, e.clone());
    assert_eq!(s.epoch(), Some(&epoch(&p, 3)));
    assert!(s.handler(&h.element).is_none());
}

#[test]
fn old_events_do_not_cancel_the_live_gesture() {
    let p = custom(
        r#"<column>
        <button text="x" on-click="action('load-details','x')"/>
        <slider min="1" max="4" bind-value="local.level"/>
        </column>"#,
    );
    let (mut s, before, old) = ready(&p);
    let v = show(&p, &p.fixtures["default"], &s);
    let live = epoch(&p, 2);
    s.on_data(&p, "popup", &v, live.clone());
    let f = &p.fixtures["default"];
    let h = &v.root().unwrap().children[0].events[0].1;
    let slider = &v.root().unwrap().children[1].id;
    let other = reference();
    let foreign = Epoch::new(&p.windows["popup"], 1, 43, 2);
    let foreign_view = show(
        &other,
        &other.fixtures["default"],
        &WindowState::new(&other.windows["popup"]),
    );
    let old_h = &before.root().unwrap().children[0].events[0].1;
    for operation in 0..11 {
        for released in [false, true] {
            assert!(s.press(&h.element, &live, Activation::Pointer, false));
            let grant =
                released.then(|| s.release(&h.element, &live, Activation::Pointer).unwrap());
            match operation {
                0 => assert!(!s.on_data(&p, "popup", &before, old.clone())),
                1 => assert!(!s.on_data(&p, "popup", &v, foreign.clone())),
                2 => assert!(!s.on_data(&p, "popup", &foreign_view, live.clone())),
                3 => assert!(!s.press(&h.element, &old, Activation::Pointer, false)),
                4 => assert!(s.release(&h.element, &old, Activation::Pointer).is_none()),
                5 => assert!(s.input(slider, json!(2), &old).is_err()),
                6 => assert_eq!(s.run(&p, h, None, &cx(f, &old)).unwrap(), None),
                7 => assert_eq!(s.run(&p, old_h, None, &cx(f, &live)).unwrap(), None),
                8 => assert_eq!(s.run(&other, h, None, &cx(f, &live)).unwrap(), None),
                9 => {
                    let mut before_state = WindowState::new(&p.windows["popup"]);
                    before_state.on_data(&p, "popup", &before, old.clone());
                    let prior = click(&mut before_state, old_h, &old);
                    assert_eq!(s.run(&p, h, Some(prior), &cx(f, &live)).unwrap(), None);
                }
                10 => {
                    let mut another = WindowState::new(&p.windows["popup"]);
                    another.on_data(&p, "popup", &v, live.clone());
                    let foreign_grant = click(&mut another, h, &live);
                    assert_eq!(
                        s.run(&p, h, Some(foreign_grant), &cx(f, &live)).unwrap(),
                        None
                    );
                }
                _ => unreachable!(),
            }
            assert_eq!(s.local["level"], 1);
            let grant = grant.or_else(|| s.release(&h.element, &live, Activation::Pointer));
            assert!(
                grant.is_some(),
                "operation {operation} cancelled a live press"
            );
            assert!(
                s.run(&p, h, grant, &cx(f, &live)).unwrap().is_some(),
                "operation {operation} cancelled a live grant"
            );
        }
    }
}
