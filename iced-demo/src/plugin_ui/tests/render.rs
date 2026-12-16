use super::{Settings, compiler::builders::*, *};
use crate::theme::DiagKind::*;
use serde_json::Value;
use std::time::Instant;

#[cfg(test)]
mod cases {
    use super::*;
    pub fn reference() -> Package {
        valid(read_package(Path::new("plugins/agent-limits")).unwrap())
    }

    pub fn fixture_view(p: &Package, name: &str, local: &Value) -> View {
        let f = &p.fixtures[name];
        render(
            p,
            "popup",
            &Scope {
                snapshot: &f.snapshot,
                local,
                settings: &f.settings,
                theme: &f.tokens,
            },
        )
    }

    pub fn show(p: &Package, snapshot: Snapshot) -> View {
        render(
            p,
            "popup",
            &Scope {
                snapshot: &snapshot,
                local: &p.windows["popup"].initial_local(),
                settings: &Settings::default(),
                theme: &json!({}),
            },
        )
    }

    pub fn ready(v: &View) -> &VNode {
        let View::Ready(root) = v else {
            panic!("{v:?}")
        };
        root
    }

    pub fn error(v: View, kind: DiagKind) -> Report {
        let View::Error(report) = v else {
            panic!("expected {kind:?}")
        };
        assert_eq!(report.diag.kind, kind, "{report:?}");
        report
    }

    pub fn large_rows() -> Value {
        let rows: Vec<_> = (0..1000).map(|i| json!({"id":i.to_string()})).collect();
        json!({"rows":rows})
    }
}
use cases::*;

#[test]
fn renders_reference_default() {
    let p = reference();
    let local = p.windows["popup"].initial_local();
    assert_eq!(local, json!({"selected":"claude","sort":"remaining"}));
    let v = fixture_view(&p, "default", &local);
    let root = ready(&v);
    let rows = &root.children[0].children;
    let order = ["codex", "claude", "antigravity", "copilot"];
    assert_eq!(rows.len(), 4);
    let [accounts] = v.collections() else {
        panic!()
    };
    assert_eq!(accounts.selection.as_deref(), Some("selected"));
    assert_eq!(accounts.keys, order);
    for (row, key) in rows.iter().zip(order) {
        assert_eq!(row.el, "detail");
        assert_eq!(row.props["selected"], key == "claude");
        assert_eq!(row.id.keys, [key]);
        assert_eq!(row.key.as_deref(), Some(key));
        assert_eq!(row.site.component_path.as_ref(), ["popup", "account-row"]);
        assert_eq!(row.events[0].1.element, row.id);
    }
    assert!(matches!(rows[1].label("title"),Some(VText::Lit(s)) if s=="Claude"));
    assert!(matches!(rows[2].label("secondary"),Some(VText::Lit(s)) if s.is_empty()));
    let handler = &rows[1].events[0].1;
    assert_eq!(handler.template, "account-row");
    assert_eq!(handler.event, "click");
    let h = handler.resolve(&p).unwrap();
    let mut budget = RenderBudget::default();
    let mut ctx = EvalContext::new(
        &Value::Null,
        &local,
        &p.fixtures["default"].settings,
        &Value::Null,
    )
    .unwrap();
    handler.captures.bind(&mut ctx, &mut budget).unwrap();
    assert_eq!(
        p.exprs.eval(h.assigns[0].1, &ctx, &mut budget).unwrap(),
        "claude"
    );
    // A component gets its props, not the caller's loop environment.
    let mut probe = Exprs::new();
    let id = probe.compile("a.id", &["a"]).unwrap();
    assert_eq!(
        probe.eval(id, &ctx, &mut budget).unwrap_err().kind,
        UiExprUndefined
    );
    let card = &root.children[1];
    let time = &card.children[1].children[0].children[2];
    assert_eq!(time.el, "time");
    assert_eq!(time.props["at"], "2026-12-13T12:25:00Z");
    assert!(
        matches!(&time.text, Some(VText::Id{id,args}) if id=="limits-reset" && args.is_empty())
    );
    assert_ne!(card.children[1].id, card.children[2].id);
    let sort = &root.children[2];
    assert_eq!(sort.binding.as_ref().unwrap().key, "sort");
    assert_eq!(sort.props["value"], "remaining");
    assert_eq!(sort.props["labels"][1], "limits-sort-used");
}

#[test]
fn reordering_keeps_focus_addresses_and_collections() {
    let p = reference();
    let mut local = p.windows["popup"].initial_local();
    let v = fixture_view(&p, "default", &local);
    local["sort"] = json!("used");
    let reversed = fixture_view(&p, "default", &local);
    assert_eq!(v.collections()[0].id, reversed.collections()[0].id);
    for (before, after) in ready(&v).children[0]
        .children
        .iter()
        .zip(ready(&reversed).children[0].children.iter().rev())
    {
        assert_eq!(before.id, after.id);
        assert_eq!(before.events[0].1.handler_id, after.events[0].1.handler_id);
    }
    local["selected"] = Value::Null;
    let cleared = fixture_view(&p, "default", &local);
    assert_eq!(ready(&cleared).children.len(), 2);
    local["sort"] = json!("not-an-option");
    error(fixture_view(&p, "empty", &local), UiBinding);
}

#[test]
fn missing_path_is_error_state() {
    let mut files = read_package(Path::new("plugins/agent-limits")).unwrap();
    let path = "ui/components/account-row.xml";
    let xml = std::str::from_utf8(&files.files[path])
        .unwrap()
        .replace(" | default('')", "");
    source(&mut files, path, &xml);
    let Snapshot::Ready(data) = &mut files.fixtures.get_mut("default").unwrap().snapshot else {
        panic!()
    };
    data["accounts"][0].as_object_mut().unwrap().remove("plan");
    let p = valid(files);
    let report = error(
        fixture_view(&p, "default", &p.windows["popup"].initial_local()),
        UiExprUndefined,
    );
    assert_eq!(report.file, path);
    assert_eq!(report.component_path, ["popup", "account-row"]);
    assert_eq!(&xml[report.range.unwrap()], "props.account.plan");
}

#[test]
fn no_snapshot_loading() {
    let p = reference();
    let View::Loading(root) = show(&p, Snapshot::Loading) else {
        panic!()
    };
    assert_eq!(root.el, "skeleton");
    assert_eq!(p.exprs.evaluation_count(), 0);
    error(show(&p, Snapshot::Error), UiUnavailable);
    assert_eq!(p.exprs.evaluation_count(), 0);
    let _ = fixture_view(&p, "default", &p.windows["popup"].initial_local());
    assert!(p.exprs.evaluation_count() > 0);
}

#[test]
fn reference_snapshot_states() {
    let p = reference();
    let local = p.windows["popup"].initial_local();
    let empty = fixture_view(&p, "empty", &local);
    assert!(ready(&empty).children[0].children.is_empty());
    assert!(empty.collections()[0].keys.is_empty());
    assert_eq!(ready(&empty).children.len(), 2);
    let stale = fixture_view(&p, "stale", &local);
    assert!(matches!(stale, View::Stale(_)));
    assert_eq!(stale.root().unwrap().children[0].children.len(), 4);
    error(fixture_view(&p, "error", &local), UiUnavailable);
    assert_eq!(
        ready(&fixture_view(&p, "long", &local)).children[0]
            .children
            .len(),
        4
    );
}

#[test]
fn budget_stops_quadratic_loop() {
    for body in [
        r#"<column for="r in data.rows" key="r.id"><text for="s in data.rows | sort('id')" key="s.id" expr-text="s.id"/></column>"#,
        r#"<text for="r in data.rows" key="r.id" expr-text="(data.rows | sort('id'))[0].id"/>"#,
    ] {
        let p = valid(popup(&format!("<list>{body}</list>")));
        let data = large_rows();
        let start = Instant::now();
        error(show(&p, Snapshot::Ready(data)), UiBudget);
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}

#[test]
fn duplicate_key() {
    let p = valid(popup(
        r#"<list><divider for="a in data.rows" key="a"/></list>"#,
    ));
    for rows in [
        json!(["one", "one"]),
        json!([""]),
        json!([null]),
        json!([123]),
    ] {
        let report = error(show(&p, Snapshot::Ready(json!({"rows":rows}))), UiKey);
        assert_eq!(report.location.line, 1);
        assert_eq!(report.range.unwrap().len(), 1);
    }
    let p = valid(popup(
        r#"<list><divider for="a in data.rows" key="a"/><spacer for="b in data.rows" key="b"/></list>"#,
    ));
    error(show(&p, Snapshot::Ready(json!({"rows":["a"]}))), UiKey);
}

#[test]
fn data_limits() {
    let p = valid(popup("<divider/>"));
    let deep = (0..17).fold(json!(true), |v, _| Value::Array(vec![v]));
    error(show(&p, Snapshot::Ready(deep)), UiLimit);
}

#[test]
fn render_is_send() {
    fn assert_send<T: Send>() {}
    assert_send::<View>();
    assert_send::<Scope<'_>>();
    assert_send::<&Package>();
}

#[test]
fn checked_dynamic_properties() {
    for (body, data, kind) in [
        (
            r#"<progress expr-amount="data.x"/>"#,
            json!(101),
            UiAttributeType,
        ),
        (
            r#"<progress amount="64" expr-level="data.x"/>"#,
            json!("danger"),
            UiAttributeType,
        ),
        (
            r#"<text expr-text="data.x"/>"#,
            json!({"not":"text"}),
            UiAttributeType,
        ),
        (
            r#"<time expr-at="data.x"/>"#,
            json!("tomorrow"),
            UiAttributeType,
        ),
        (
            r#"<toggle expr-value="data.x"/>"#,
            json!("false"),
            UiAttributeType,
        ),
        (
            r#"<input type="number" expr-value="data.x"/>"#,
            json!("12"),
            UiAttributeType,
        ),
        (
            r#"<slider value="5" expr-max="data.x"/>"#,
            json!(4),
            UiAttributeType,
        ),
        (
            r#"<slider value="5" expr-step="data.x"/>"#,
            json!(0),
            UiAttributeType,
        ),
        (r#"<icon expr-name="data.x"/>"#, json!("warning"), UiAsset),
        (
            r#"<image expr-src="data.x"/>"#,
            json!("no-such-id"),
            UiAsset,
        ),
        (
            r#"<list><divider for="a in data.x" key="a.id"/></list>"#,
            json!(123),
            UiForSyntax,
        ),
        (
            r#"<scroll><divider for="a in data.x" key="a"/></scroll>"#,
            json!(["a", "b"]),
            UiChildren,
        ),
    ] {
        let p = valid(popup(body));
        error(show(&p, Snapshot::Ready(json!({"x":data}))), kind);
    }
    let mut files = popup(r#"<image expr-src="data.icon"/>"#);
    files.images = read_package(Path::new("plugins/agent-limits"))
        .unwrap()
        .images;
    let p = valid(files);
    error(
        show(&p, Snapshot::Ready(json!({"icon":"icons/codex.svg"}))),
        UiAsset,
    );
    assert_eq!(
        ready(&show(&p, Snapshot::Ready(json!({"icon":"codex"})))).props["src"],
        "codex"
    );
}

#[test]
fn calls_check_types_and_keep_actual_path() {
    let mut files = popup(r#"<outer-item prop-row="data.row"/>"#);
    component(
        &mut files,
        "outer-item",
        "row:object",
        r#"<inner-item prop-name="props.row.name"/>"#,
    );
    component(
        &mut files,
        "inner-item",
        "name:string",
        r#"<text expr-text="props.name"/>"#,
    );
    let p = valid(files);
    let report = error(
        show(&p, Snapshot::Ready(json!({"row":{"name":10}}))),
        UiPropType,
    );
    assert_eq!(report.component_path, ["popup", "outer-item"]);
    assert_eq!(report.file, "ui/components/outer-item.xml");
    let v = show(&p, Snapshot::Ready(json!({"row":{"name":"yes"}})));
    let node = ready(&v);
    assert_eq!(
        node.site.component_path.as_ref(),
        ["popup", "outer-item", "inner-item"]
    );
    assert!(matches!(&node.text,Some(VText::Lit(s)) if s=="yes"));
}

#[test]
fn typed_labels_and_one_localisation_allowance() {
    let mut files = popup(
        r#"<meter label="Hello" caption-id="count" caption-args='{"n":"data.n"}' amount="80"/>"#,
    );
    source(&mut files, "languages/en/main.ftl", "count = Count: { $n }");
    let p = valid(files);
    let v = show(&p, Snapshot::Ready(json!({"n":17})));
    let root = ready(&v);
    assert!(matches!(root.label("label"),Some(VText::Lit(s)) if s=="Hello"));
    assert!(
        matches!(root.label("caption"),Some(VText::Id{id,args}) if id=="count" && args==&[("n".into(),json!(17))])
    );
    let mut budget = v.localisation_budget();
    assert_eq!(budget.text_left(), limits::OUTPUT_TEXT - 5);
    assert!(budget.remaining() < limits::RENDER_BUDGET);
    budget.text(limits::OUTPUT_TEXT - 5).unwrap();
    assert_eq!(budget.text(1).unwrap_err().kind, UiBudget);
    error(show(&p, Snapshot::Ready(json!({"n":true}))), UiFluentArgs);
}

#[test]
fn text_and_capture_limits_apply_to_expansion() {
    let mut files = popup(
        r#"<list><row-card for="i in data.rows" key="i" prop-payload="data.payload"/></list>"#,
    );
    component(
        &mut files,
        "row-card",
        "payload:object",
        r#"<button text="x" on-click="action('x', props.payload)"/>"#,
    );
    let p = valid(files);
    let rows: Vec<_> = (0..140).map(|i| i.to_string()).collect();
    let data = json!({"rows":rows,"payload":{"text":"a".repeat(4096)}});
    error(show(&p, Snapshot::Ready(data.clone())), UiBudget);
    let p = valid(popup(
        r#"<list><text for="i in data.rows" key="i" expr-text="data.payload.text"/></list>"#,
    ));
    error(show(&p, Snapshot::Ready(data)), UiBudget);

    // One captured binding reused by many events must not copy the payload.
    let many = r#"<button text="a" on-click="action('x', props.payload)"/>"#.repeat(150);
    let mut files = popup(r#"<one-card prop-payload="data.payload"/>"#);
    component(
        &mut files,
        "one-card",
        "payload:object",
        &format!("<row>{many}</row>"),
    );
    let p = valid(files);
    let v = show(
        &p,
        Snapshot::Ready(json!({"payload":{"text":"a".repeat(4096)}})),
    );
    assert_eq!(ready(&v).children.len(), 150);
}

#[test]
fn expanded_nodes_and_depth_are_bounded() {
    let mut files = popup("<node-0/>");
    for i in 0..13 {
        let next = i + 1;
        component(
            &mut files,
            &format!("node-{i}"),
            "",
            &format!("<column><node-{next}/><node-{next}/></column>"),
        );
    }
    component(&mut files, "node-13", "", "<divider/>");
    error(show(&valid(files), Snapshot::Ready(json!({}))), UiBudget);
    // Defence in depth, independently of the static graph check.
    let mut p = valid(popup("<column><divider/></column>"));
    let node = &mut p.windows.get_mut("popup").unwrap().root;
    for _ in 0..limits::EXPANDED_DEPTH {
        let inner = std::mem::replace(&mut node.node, NodeKind::If { branches: vec![] });
        node.node = NodeKind::If {
            branches: vec![(
                None,
                TNode {
                    site: node.site.clone(),
                    attrs: Default::default(),
                    node: inner,
                },
            )],
        };
    }
    error(show(&p, Snapshot::Ready(json!({}))), UiBudget);
}

#[test]
fn only_secret_presence_reaches_view() {
    let p = valid(popup(
        r#"<button text="yes" expr-enabled="settings.has('token')" on-click="action('x')"/>"#,
    ));
    let marker = "do-not-export-this-setting";
    let rejected = Settings::validate(
        &p.manifest.fields,
        [("token".into(), json!(marker))].into_iter().collect(),
        Default::default(),
    )
    .unwrap_err();
    assert_eq!(rejected, UiSecret);
    let settings = Settings::validate(
        &p.manifest.fields,
        Default::default(),
        [("token".into(), true)].into(),
    )
    .unwrap();
    let v = render(
        &p,
        "popup",
        &Scope {
            snapshot: &Snapshot::Ready(json!({})),
            local: &json!({}),
            settings: &settings,
            theme: &json!({}),
        },
    );
    assert_eq!(ready(&v).props["enabled"], true);
    assert!(!format!("{v:?} {rejected:?}").contains(marker));
}

#[test]
fn nested_row_keys_and_handler_scopes() {
    let p = valid(popup(
        r#"
        <list>
          <column for="group in data.groups" key="group.id">
            <row for="item in group.items" key="item.id">
              <divider if="item.skip"/>
              <button else="true" expr-text="item.id" on-click="action('x', group.id, item.id)"/>
            </row>
          </column>
        </list>"#,
    ));
    let groups = json!({"groups":[
        {"id":"a","items":[{"id":"one","skip":false}]},
        {"id":"b","items":[{"id":"one","skip":false}]}
    ]});
    let v = show(&p, Snapshot::Ready(groups));
    let [outer, first, second] = v.collections() else {
        panic!()
    };
    assert_eq!(outer.keys, ["a", "b"]);
    assert_eq!(first.id.keys, ["a"]);
    assert_eq!(second.id.keys, ["b"]);
    for (n, group) in ready(&v).children.iter().zip(["a", "b"]) {
        let button = &n.children[0].children[0];
        let h = &button.events[0].1;
        assert_eq!(h.element.keys, [group, "one"]);
        let settings = Settings::default();
        let mut ctx =
            EvalContext::new(&Value::Null, &Value::Null, &settings, &Value::Null).unwrap();
        let mut budget = RenderBudget::default();
        h.captures.bind(&mut ctx, &mut budget).unwrap();
        let Some(EffectSpec::Action { args, .. }) = &h.resolve(&p).unwrap().effect else {
            panic!()
        };
        assert_eq!(p.exprs.eval(args[0], &ctx, &mut budget).unwrap(), group);
        assert_eq!(p.exprs.eval(args[1], &ctx, &mut budget).unwrap(), "one");
    }
}

#[test]
fn keyed_component_can_itself_repeat() {
    let mut files = popup(r#"<tile-group for="g in data" key="g.id" prop-rows="g.rows"/>"#);
    component(
        &mut files,
        "tile-group",
        "rows:array",
        r#"<badge for="r in props.rows" key="r" expr-text="r"/>"#,
    );
    let p = valid(files);
    let v = show(
        &p,
        Snapshot::Ready(json!([{"id":"one","rows":[]},{"id":"two","rows":["r"]}])),
    );
    let groups = &ready(&v).children;
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].key.as_deref(), Some("one"));
    assert!(groups[0].children.is_empty());
    assert_eq!(groups[1].key.as_deref(), Some("two"));
    assert_eq!(groups[1].children[0].id.keys, ["two", "r"]);
}

#[test]
fn root_values_pay_once_before_vm_conversion() {
    let p = valid(popup(
        r#"<column><text expr-text="data.a"/><text expr-text="data.a"/></column>"#,
    ));
    let render_cost = |b: &str| {
        let v = show(&p, Snapshot::Ready(json!({"a":"x","b":b})));
        assert_eq!(ready(&v).children.len(), 2);
        limits::RENDER_BUDGET - v.localisation_budget().remaining()
    };
    assert_eq!(render_cost(&"x".repeat(4096)) - render_cost(""), 128);
}

#[test]
fn slider_points_to_the_failed_bound() {
    let slider = r#"<slider value="5" expr-min="data.low" expr-max="data.high"/>"#;
    let files = popup(slider);
    let source = String::from_utf8(files.files["ui/popup.xml"].clone()).unwrap();
    let p = valid(files);
    for (low, high, expected) in [(0, 4, "data.high"), (6, 10, "data.low"), (9, 2, slider)] {
        let v = show(&p, Snapshot::Ready(json!({"low":low,"high":high})));
        let report = error(v, UiAttributeType);
        assert_eq!(&source[report.range.unwrap()], expected);
    }
}
