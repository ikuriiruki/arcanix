use super::*;
use crate::{
    i18n::{Arg, Localiser, PackSet},
    theme::DiagKind::*,
};

#[cfg(test)]
pub(super) mod builders {
    use super::*;
    pub fn popup(body: &str) -> PackageFiles {
        let d = package(MANIFEST);
        write(
            d.path(),
            "ui/popup.xml",
            format!(r#"<window format="1" kind="popup">{body}</window>"#),
        );
        read_package(d.path()).unwrap()
    }
    pub fn source(p: &mut PackageFiles, path: &str, s: &str) {
        p.files.insert(path.into(), s.as_bytes().to_owned());
    }
    pub fn component(p: &mut PackageFiles, name: &str, props: &str, body: &str) {
        source(
            p,
            &format!("ui/components/{name}.xml"),
            &format!(r#"<component format="1" name="{name}" props="{props}">{body}</component>"#),
        )
    }
    pub fn valid(p: PackageFiles) -> Package {
        let (pkg, reports) = compile(p);
        assert!(reports.is_empty(), "{reports:?}");
        pkg.unwrap()
    }
    pub fn fails(p: PackageFiles, kind: DiagKind) -> Report {
        let (pkg, reports) = compile(p);
        assert!(pkg.is_none(), "{kind:?} should fail");
        reports
            .iter()
            .find(|r| r.diag.kind == kind && r.severity == Severity::Error)
            .unwrap_or_else(|| panic!("expected {kind:?}, got {reports:?}"))
            .clone()
    }
}
use builders::*;

#[test]
fn compiles_reference() {
    let p = valid(read_package(Path::new("plugins/agent-limits")).unwrap());
    assert_eq!(p.windows.len(), 1);
    assert_eq!(p.components.len(), 2);
    let t = &p.windows["popup"];
    assert_eq!(t.kind, WindowKind::Popup);
    let NodeKind::El { children, .. } = &t.root.node else {
        panic!()
    };
    let NodeKind::El { children: rows, .. } = &children[0].node else {
        panic!()
    };
    assert_eq!(rows.len(), 1);
    let NodeKind::For {
        var,
        list,
        key,
        body,
        selection,
    } = &rows[0].node
    else {
        panic!()
    };
    assert_eq!(var, "a");
    assert_eq!(selection.as_deref(), Some("selected"));
    assert!(matches!(&body.node,NodeKind::Call{component,..} if component=="account-row"));
    assert!(
        p.exprs
            .references(*list)
            .iter()
            .any(|r| r.root == "data" && r.first_field() == Some("accounts"))
    );
    let key_ref = &p.exprs.references(*key)[0];
    assert_eq!((&*key_ref.root, key_ref.first_field()), ("a", Some("id")));
    assert_eq!(rows[0].attr_site("key").location.line, 6);
    let NodeKind::El {
        binding: Some(b), ..
    } = &children[2].node
    else {
        panic!()
    };
    assert_eq!(b.key, "sort");
    assert_eq!(b.site.location.line, 17);
    assert!(p.strings.has("limits-reset"));
    assert_eq!(p.fixtures.len(), 5);
    fn send_sync<T: Send + Sync>() {}
    send_sync::<Package>();
}

#[test]
fn broken_examples() {
    let mut count = 0;
    for dir in fs::read_dir("plugins/broken").unwrap() {
        let path = dir.unwrap().path();
        if !path.is_dir() {
            continue;
        }
        let expected = fs::read_to_string(path.join("expected.txt")).unwrap();
        let reports = match read_package(&path) {
            Ok(p) => {
                let (pkg, reports) = compile(p);
                assert!(pkg.is_none());
                reports
            }
            Err(reports) => reports,
        };
        let errors = reports
            .iter()
            .filter(|r| r.severity == Severity::Error)
            .collect::<Vec<_>>();
        assert!(
            !errors.is_empty()
                && errors
                    .iter()
                    .all(|r| r.diag.kind.id() == format!("error-{}", expected.trim())),
            "{path:?}: {reports:?}"
        );
        count += 1;
    }
    assert_eq!(count, 14);
}

#[test]
fn plugin_strings_isolated() {
    let mut p = popup(r#"<text text-id="nav-menu"/>"#);
    source(
        &mut p,
        "languages/en/main.ftl",
        "nav-menu = My menu\nextra = Fallback",
    );
    source(&mut p, "languages/ru/main.ftl", "nav-menu = Своё меню");
    let l = Localiser::new("ru", &[], &PackSet::builtin());
    let app = l.t("nav-menu", &[]);
    let strings = valid(p).strings;
    assert_eq!(l.t("nav-menu", &[]), app);
    assert_ne!(app, "Своё меню");
    assert_eq!(strings.t(&l, "nav-menu", &[]), "Своё меню");
    assert_eq!(strings.t(&l, "extra", &[]), "Fallback");
    assert_eq!(strings.t(&l, "nav-controls", &[]), "nav-controls");
    let l = Localiser::new("en-XA", &[], &PackSet::builtin());
    assert!(strings.t(&l, "nav-menu", &[]).starts_with("[!!"));
}

#[test]
fn untrusted_plugin_fluent() {
    for s in [
        "oops = {",
        "-bad = { $x }\ntitle = { -bad }",
        "one = { two }\ntwo = { one }",
        "x = { missing }",
        "x = { NUMBER($n) }",
        "x = { 1234567890123 }",
        "x = { $n }\n    .attr = bad",
        "x = { a }\na = { a }",
        &format!("x = {}", "{ $n }".repeat(17)),
        &format!("x = {}", "x".repeat(4097)),
    ] {
        let mut p = popup("<column/>");
        source(&mut p, "languages/en/main.ftl", s);
        let report = fails(p, UiFluent);
        assert_eq!(report.file, "languages/en/main.ftl");
    }
    for (file, s, kind) in [
        (
            "languages/en/second.ftl",
            "title = Duplicate",
            UiFluentDuplicate,
        ),
        ("languages/ru/other.ftl", "other = Нет", UiMissingFluentId),
        ("languages/ru/other.ftl", "title = { $x }", UiFluentArgs),
        ("languages/ru/other.ftl", "title = { missing }", UiFluent),
    ] {
        let mut p = popup("<column/>");
        source(&mut p, file, s);
        assert_eq!(fails(p, kind).file, file);
    }
    let mut p = popup("<column/>");
    for i in 0..64 {
        source(&mut p, &format!("languages/en/{i}.ftl"), "")
    }
    fails(p, UiLimit);
}

#[test]
fn cross_file_time_and_select_schema() {
    let mut p = popup(
        r#"<row><time at="2026-12-13T00:00:00Z" text-id="reset"/>
    <text text-id="count" text-args='{"n":"data.count"}'/></row>"#,
    );
    source(
        &mut p,
        "languages/en/main.ftl",
        "reset = resets { formatted }\ncount = { $n ->\n [one] One\n *[other] Many\n }",
    );
    source(&mut p, "languages/en/shared.ftl", "formatted = { $time }");
    let s = valid(p).strings;
    let l = Localiser::new("en", &[], &PackSet::builtin());
    assert!(
        s.t(&l, "reset", &[("time", Arg::S("soon".into()))])
            .contains("soon")
    );
    assert_eq!(s.t(&l, "count", &[("n", Arg::N(1.0))]), "One");
    for body in [
        r#"<text text-id="title"/>"#,
        r#"<time expr-at="data.t" text-id="title" text-args='{"time":"data.raw"}'/>"#,
        r#"<text text-id="title" text-args='{"time":"data.t","time":"data.u"}'/>"#,
    ] {
        let mut p = popup(body);
        source(&mut p, "languages/en/main.ftl", "title = { $time }");
        fails(p, UiFluentArgs);
    }
}

#[test]
fn structural_constraints() {
    for (body, kind) in [
        (r#"<header/>"#, UiReserved),
        (
            r#"<text text="a" on-click="open('x')"/>"#,
            UiUnknownAttribute,
        ),
        (r#"<button text="a" variant="confirm"/>"#, UiForbiddenStyle),
        (r#"<text text="a"><spacer/></text>"#, UiChildren),
        (r#"<scroll><row/><column/></scroll>"#, UiChildren),
        (
            r#"<column><text if="true" text="x"/><spacer/><spacer else="true"/></column>"#,
            UiElse,
        ),
        (
            r#"<column><spacer if="true"/><spacer else="false"/></column>"#,
            UiElse,
        ),
        (
            r#"<column><spacer if="true"/><spacer else="true"/><spacer else-if="true"/></column>"#,
            UiElse,
        ),
        (r#"<text key="data.id" text="x"/>"#, UiKey),
        (
            r#"<text for="a in data.rows" key="  " text="x"/>"#,
            UiForWithoutKey,
        ),
        (
            r#"<row for="a in data.rows" key="a.id"><row for="a in a.tags" key="a.id"/></row>"#,
            UiShadowedRoot,
        ),
        (r#"<missing-tile prop-x="data.name"/>"#, UiComponentUnknown),
        (
            r#"<button text="x" on-click="open('missing')"/>"#,
            UiOpenTarget,
        ),
        (r#"<button text="x" on-click="action('X')"/>"#, UiActionId),
        (r#"<text if="false" expr-text="props.name"/>"#, UiExprRoot),
        (r#"<text expr-text="settings['token']"/>"#, UiSecret),
        (r#"<input bind-value="settings.display"/>"#, UiReserved),
        (r#"<text expr-text="settings.unknown"/>"#, UiSettings),
    ] {
        fails(popup(body), kind);
    }
    valid(popup(
        r#"<row><text if="settings.has('token')" expr-text="settings.display"/><!-- OK -->
    <column else-if="true"/><row else="true"/></row>"#,
    ));
}

#[test]
fn root_attributes_and_locals() {
    for (xml, kind) in [
        (
            r#"<window format="1" kind="popup" on-click="action('bad')"><row/></window>"#,
            UiUnknownAttribute,
        ),
        (
            r#"<window format="1" kind="settings"><row/></window>"#,
            UiRoot,
        ),
        (
            r#"<window format="2" kind="popup"><row/></window>"#,
            UiFormatUnsupported,
        ),
        (
            r#"<window format="1" kind="popup" local='{"n":1}' local-types='{"n":"string"}'><row/></window>"#,
            UiLocalType,
        ),
        (
            r#"<window format="1" kind="popup" local='{"n":1,"n":2}' local-types='{"n":"number"}'><row/></window>"#,
            UiLocalType,
        ),
        (
            r#"<window format="1" kind="popup" local='{"n":1}' local-types='{"n":"number"}'><toggle bind-value="local.n"/></window>"#,
            UiBinding,
        ),
    ] {
        let mut p = popup("<column/>");
        source(&mut p, "ui/popup.xml", xml);
        fails(p, kind);
    }
    let mut p = popup("<column/>");
    p.reports.push(Report {
        severity: Severity::Warning,
        ..Report::new(UiVariants, "plugin.toml")
    });
    let (pkg, r) = compile(p);
    assert!(pkg.is_some());
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].diag.kind, UiVariants);
}

#[test]
fn typed_properties_and_slots() {
    for (xml, kind) in [
        (r#"<text/>"#, UiMissingAttribute),
        (r#"<text text="x" expr-text="data.a"/>"#, UiPropertyConflict),
        (
            r#"<meter label="x" label-id="title" amount="4"/>"#,
            UiPropertyConflict,
        ),
        (r#"<meter label-args='{}' amount="4"/>"#, UiFluentArgs),
        (r#"<button expr-text="true"/>"#, UiAttributeType),
        (r#"<progress amount="101"/>"#, UiAttributeType),
        (r#"<progress expr-amount="-5"/>"#, UiAttributeType),
        (
            r#"<time timer="d" expr-at="data.timestamp"/>"#,
            UiPropertyConflict,
        ),
        (r#"<icon name="warning"/>"#, UiAsset),
        (r#"<image src="../escape.png"/>"#, UiAsset),
        (
            r#"<segments values='["a"]' labels='["title"]' value="b"/>"#,
            UiAttributeType,
        ),
        (
            r#"<segments values='["a","b"]' labels='["title"]' expr-value="data.a"/>"#,
            UiAttributeType,
        ),
        (
            r#"<segments values='["a"]' labels='["bad"]' value="a"/>"#,
            UiMissingFluentId,
        ),
        (
            r#"<slider min="5" max="4" expr-value="data.v"/>"#,
            UiAttributeType,
        ),
        (r#"<slider value="5" step="0"/>"#, UiAttributeType),
        (r#"<input type="number" value="s"/>"#, UiAttributeType),
        (
            r#"<toggle value="true" bind-value="local.x"/>"#,
            UiPropertyConflict,
        ),
    ] {
        fails(popup(xml), kind);
    }
    valid(popup(
        r#"<stack><input type="number" value="42"/><checkbox value="true"/><icon name="timer"/><action text-id="title"/></stack>"#,
    ));
}

#[test]
fn component_contracts_even_when_unused() {
    for (props, body, kind) in [
        ("data:bool", "<row/>", UiShadowedRoot),
        ("x:object, x:bool", "<row/>", UiPropUnknown),
        ("x:unknown", "<row/>", UiPropType),
        (
            "x:object",
            r#"<text expr-text="props.bad"/>"#,
            UiPropUnknown,
        ),
        (
            "",
            r#"<text if="false" expr-text="local.missing"/>"#,
            UiUndeclaredLocal,
        ),
        ("", r#"<text expr-text="settings.token"/>"#, UiSecret),
        (
            "",
            r#"<button text="x" on-click="action('a',wrong.x)"/>"#,
            UiExprRoot,
        ),
    ] {
        let mut p = popup("<column/>");
        component(&mut p, "unused", props, body);
        fails(p, kind);
    }
    for (call, kind) in [
        (r#"<item/>"#, UiPropMissing),
        (r#"<item prop-other="true"/>"#, UiPropUnknown),
        (r#"<item prop-checked="'yes'"/>"#, UiPropType),
        (r#"<item prop-checked="settings.display"/>"#, UiPropType),
        (
            r#"<item prop-checked="true" text="x"/>"#,
            UiUnknownAttribute,
        ),
        (r#"<item prop-checked="true"><row/></item>"#, UiChildren),
    ] {
        let mut p = popup(call);
        component(
            &mut p,
            "item",
            "checked:bool",
            r#"<toggle expr-value="props.checked"/>"#,
        );
        fails(p, kind);
    }
}

#[test]
fn contextual_graph_checks() {
    for (body, kind) in [
        (
            r#"<button text="x" on-click="action('try')"/>"#,
            UiSettingsEffect,
        ),
        (
            r#"<button text="x" on-click="open('main')"/>"#,
            UiSettingsEffect,
        ),
    ] {
        let mut p = popup("<column/>");
        p.manifest.ui.settings = Some("ui/settings.xml".into());
        p.manifest
            .ui
            .windows
            .insert("main".into(), "ui/main.xml".into());
        source(
            &mut p,
            "ui/main.xml",
            r#"<window format="1" kind="window"><column/></window>"#,
        );
        source(
            &mut p,
            "ui/settings.xml",
            r#"<window format="1" kind="settings"><outer/></window>"#,
        );
        component(&mut p, "outer", "", "<inner/>");
        component(&mut p, "inner", "", body);
        let r = fails(p, kind);
        assert_eq!(r.component_path, ["settings", "outer", "inner"]);
    }
    for body in [
        r#"<input value="x"/>"#,
        r#"<toggle bind-value="local.foo"/>"#,
    ] {
        let mut p = popup(r#"<outer for="item in data.rows" key="item.id"/>"#);
        component(&mut p, "outer", "", "<inner/>");
        component(&mut p, "inner", "", body);
        fails(p, UiRepeatedInput);
    }
    let mut p = popup("<item-0/>");
    for i in 0..34 {
        component(
            &mut p,
            &format!("item-{i}"),
            "",
            &format!("<row><item-{}/></row>", i + 1),
        );
    }
    component(&mut p, "item-34", "", "<row/>");
    fails(p, UiLimit);
}

#[test]
fn diagnostics_keep_sites_and_component_paths() {
    let mut p = popup("<outer/>");
    component(&mut p, "outer", "", "<inner/>");
    let xml = r#"<component format="1" name="inner">
    <button text="あ" on-click="action('x',dta.name)"/>
    </component>"#;
    source(&mut p, "ui/components/inner.xml", xml);
    let r = fails(p, UiExprRoot);
    assert_eq!(r.component_path, ["popup", "outer", "inner"]);
    assert_eq!(r.suggestion.as_deref(), Some("data"));
    assert_eq!(r.location.line, 2);
    assert_eq!(
        r.location.col,
        1 + xml
            .lines()
            .nth(1)
            .unwrap()
            .split("dta")
            .next()
            .unwrap()
            .chars()
            .count()
    );
    assert_eq!(r.range.unwrap().start, xml.find("dta").unwrap());
    assert!(!format!("{:?}", r.diag).contains("あ"));
}

#[test]
fn schema_is_explicit_not_a_fixture() {
    let body = r#"<button if="false" text="x" on-click="action('a',data.missing)"/>"#;
    valid(popup(body));
    let (p, r) = compile_with_schema(
        popup(body),
        &|path| !matches!(path.first(),Some(PathPart::Field(f)) if f=="missing"),
    );
    assert!(p.is_none());
    assert_eq!(r[0].diag.kind, UiDataPath);
}

#[test]
fn selection_belongs_only_to_matching_key() {
    let mut p = read_package(Path::new("plugins/agent-limits")).unwrap();
    let xml = std::str::from_utf8(&p.files["ui/components/account-row.xml"])
        .unwrap()
        .replace(
            "local.selected == props.account.id",
            "local.selected == props.account.name",
        );
    source(&mut p, "ui/components/account-row.xml", &xml);
    let pkg = valid(p);
    let NodeKind::El { children, .. } = &pkg.windows["popup"].root.node else {
        panic!()
    };
    let NodeKind::El { children: rows, .. } = &children[0].node else {
        panic!()
    };
    assert!(matches!(
        rows[0].node,
        NodeKind::For {
            selection: None,
            ..
        }
    ));
}

#[test]
fn shared_components_are_checked_per_caller_and_repeat_scope() {
    let mut p = popup("<entry/>");
    source(
        &mut p,
        "ui/popup.xml",
        r#"<window format="1" kind="popup" local='{"label":"ok"}' local-types='{"label":"string"}'><entry/></window>"#,
    );
    p.manifest
        .ui
        .windows
        .insert("main".into(), "ui/main.xml".into());
    source(
        &mut p,
        "ui/main.xml",
        r#"<window format="1" kind="window"><entry/></window>"#,
    );
    component(&mut p, "entry", "", r#"<text expr-text="local.label"/>"#);
    let r = fails(p, UiUndeclaredLocal);
    assert_eq!(r.component_path, ["main", "entry"]);
    let mut p = popup(r#"<row><entry/><entry for="a in data.rows" key="a.id"/></row>"#);
    component(&mut p, "entry", "", r#"<input value="ok"/>"#);
    fails(p, UiRepeatedInput);
    let mut p = popup("<column/>");
    component(&mut p, "first", "", "<second/>");
    component(&mut p, "second", "", "<first/>");
    fails(p, UiComponentCycle);
    let mut p = popup("<column/>");
    component(
        &mut p,
        "bad",
        "enabled:bool",
        r#"<text expr-text="props.enabled.name"/>"#,
    );
    fails(p, UiPropType);
}

#[test]
fn bounded_component_dag_and_forwarded_selection() {
    // More than 2^25 expanded leaves, but only 27 source files to compile.
    let mut p = popup("<node-0/>");
    for i in 0..25 {
        component(
            &mut p,
            &format!("node-{i}"),
            "",
            &format!("<row><node-{0}/><node-{0}/></row>", i + 1),
        );
    }
    component(&mut p, "node-25", "", "<column/>");
    assert_eq!(valid(p).components.len(), 26);

    let mut p = read_package(Path::new("plugins/agent-limits")).unwrap();
    let xml = std::str::from_utf8(&p.files["ui/popup.xml"])
        .unwrap()
        .replace("account-row", "wrapper")
        .replace("prop-account", "prop-row");
    source(&mut p, "ui/popup.xml", &xml);
    component(
        &mut p,
        "wrapper",
        "row:object",
        r#"<account-row prop-account="props.row"/>"#,
    );
    let pkg = valid(p);
    let NodeKind::El { children, .. } = &pkg.windows["popup"].root.node else {
        panic!()
    };
    let NodeKind::El { children: rows, .. } = &children[0].node else {
        panic!()
    };
    assert!(matches!(&rows[0].node,NodeKind::For{selection:Some(k),..} if k=="selected"));
}

#[test]
fn per_language_limits_include_ignored_entries() {
    let d = package(MANIFEST);
    for i in 0..64 {
        write(d.path(), &format!("languages/en/{i}.txt"), "");
    }
    assert_eq!(kind(d.path()), UiLimit);
}

#[test]
fn transitive_fluent_parameters_and_output_fallback() {
    let mut p = popup("<row/>");
    source(
        &mut p,
        "languages/en/main.ftl",
        "title = Title\nother = { $v }",
    );
    source(
        &mut p,
        "languages/ru/main.ftl",
        "title = { other }\nother = { $v }",
    );
    fails(p, UiFluentArgs);
    let mut p = popup("<row/>");
    source(&mut p, "languages/en/main.ftl", "title = { $v }");
    source(&mut p, "languages/ru/main.ftl", "title = { $v } and { $v }");
    let l = Localiser::new("ru", &[], &PackSet::builtin());
    let strings = valid(p).strings;
    let input = "x".repeat(3000);
    assert_eq!(
        strings.t(&l, "title", &[("v", Arg::S(input.clone()))]),
        input
    );
    assert_eq!(strings.t(&l, "title", &[]), "title");
}

#[test]
fn local_type_requirements_in_components_are_checked_per_window() {
    for (good_popup, bad_main, body, kind) in [
        (
            r#""yes","string""#,
            "false,\"bool\"",
            r#"<leaf if="false" prop-title="local.x"/>"#,
            UiPropType,
        ),
        (
            "18,\"number\"",
            r#""yes","string""#,
            r#"<value if="false" expr-number="local.x"/>"#,
            UiAttributeType,
        ),
        (
            "18,\"number\"",
            "false,\"bool\"",
            r#"<text if="false" text-id="title" text-args='{"x":"local.x"}'/>"#,
            UiFluentArgs,
        ),
    ] {
        let package_for = |regular_decl: &str| {
            let mut p = popup("<outer/>");
            let window = |kind: &str, decl: &str| {
                let (value, ty) = decl.split_once(',').unwrap();
                format!(
                    r#"<window format="1" kind="{kind}" local='{{"x":{value}}}' local-types='{{"x":{ty}}}'><outer/></window>"#
                )
            };
            source(&mut p, "ui/popup.xml", &window("popup", good_popup));
            // Sort after popup so a valid first caller cannot mask the error.
            p.manifest
                .ui
                .windows
                .insert("regular".into(), "ui/regular.xml".into());
            source(&mut p, "ui/regular.xml", &window("window", regular_decl));
            source(&mut p, "languages/en/main.ftl", "title = { $x }");
            component(&mut p, "outer", "", "<inner/>");
            component(&mut p, "inner", "", body);
            component(
                &mut p,
                "leaf",
                "title:string",
                r#"<text expr-text="props.title"/>"#,
            );
            p
        };
        let r = fails(package_for(bad_main), kind);
        assert_eq!(r.component_path, ["regular", "outer", "inner"]);
        assert_eq!(r.file, "ui/components/inner.xml");
        valid(package_for(good_popup));
    }
}

#[test]
fn selection_can_be_passed_as_a_boolean_prop() {
    for (selected, expected) in [
        ("local.selected == a.id", Some("selected")),
        ("a.id == local.selected", Some("selected")),
        ("local.selected == a.name", None),
        ("local.selected != a.id", None),
        ("local.selected == a.id and false", None),
    ] {
        let mut p = read_package(Path::new("plugins/agent-limits")).unwrap();
        let popup = std::str::from_utf8(&p.files["ui/popup.xml"])
            .unwrap()
            .replace("account-row", "forward-0")
            .replace(
                r#"prop-account="a""#,
                &format!(r#"prop-record="a" prop-active="{selected}""#),
            );
        let row = std::str::from_utf8(&p.files["ui/components/account-row.xml"])
            .unwrap()
            .replace("account:object", "account:object, selected:bool")
            .replace("local.selected == props.account.id", "props.selected");
        source(&mut p, "ui/popup.xml", &popup);
        source(&mut p, "ui/components/account-row.xml", &row);
        // A shared DAG of bool forwarding calls must stay a DAG. Its
        // flattened tree would have over one million copies of the row.
        for i in 0..20 {
            let next = if i == 19 {
                r#"<account-row prop-account="props.record" prop-selected="props.active"/>"#.into()
            } else {
                format!(
                    r#"<forward-{} prop-record="props.record" prop-active="props.active"/>"#,
                    i + 1
                )
            };
            component(
                &mut p,
                &format!("forward-{i}"),
                "record:object, active:bool",
                &format!("<row>{next}{next}</row>"),
            );
        }
        let pkg = valid(p);
        let NodeKind::El { children, .. } = &pkg.windows["popup"].root.node else {
            panic!()
        };
        let NodeKind::El { children: rows, .. } = &children[0].node else {
            panic!()
        };
        let NodeKind::For { selection, .. } = &rows[0].node else {
            panic!()
        };
        assert_eq!(selection.as_deref(), expected, "{selected}");
    }
}

#[test]
fn scroll_requires_exactly_one_xml_child() {
    for body in [
        r#"<scroll><row if="true"/><row else="true"/></scroll>"#,
        r#"<scroll><row if="true"/><!-- comment --><row else-if="false"/></scroll>"#,
    ] {
        fails(popup(body), UiChildren);
    }
    valid(popup(
        r#"<scroll><column><row if="true"/><row else="true"/></column></scroll>"#,
    ));
}

#[test]
fn invalid_nested_declarations_keep_recoverable_component_paths() {
    for (src, code) in [
        ("<component><bad", UiXml),
        (
            "<component format=\"1\" name=\"inner\" props=\"x:bad\"><row/></component>",
            UiPropType,
        ),
    ] {
        let mut p = popup("<outer/>");
        component(&mut p, "outer", "", "<inner/>");
        source(&mut p, "ui/components/inner.xml", src);
        let r = fails(p, code);
        assert_eq!(r.component_path, ["popup", "outer", "inner"]);
        assert_eq!(r.file, "ui/components/inner.xml");
        assert!(r.range.is_some());
    }
    let mut p = popup("<outer/>");
    source(
        &mut p,
        "ui/components/outer.xml",
        r#"<component format="1" name="outer" props="x:bad"><inner/></component>"#,
    );
    source(&mut p, "ui/components/inner.xml", "<component><bad");
    assert_eq!(fails(p, UiXml).component_path, ["popup", "outer", "inner"]);
}
