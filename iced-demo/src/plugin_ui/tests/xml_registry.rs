use super::*;
use std::collections::BTreeSet;

#[test]
fn xml_rejects() {
    for case in ["vue-shorthand", "dtd"] {
        let root = Path::new("plugins/broken").join(case);
        let source = fs::read_to_string(root.join("ui/popup.xml")).unwrap();
        let err = parse_xml("ui/popup.xml", &source).unwrap_err();
        assert_eq!(err.len(), 1);
        assert_eq!(
            err[0].diag.kind.id().strip_prefix("error-").unwrap(),
            fs::read_to_string(root.join("expected.txt"))
                .unwrap()
                .trim()
        );
    }
    for source in [
        "<x xmlns:x='urn:a' x:id='test'/>",
        "<x xmlns='urn:a'/>",
        "<x xmlns=''/>",
        "<x xmlns:xml='http://www.w3.org/XML/1998/namespace'/>",
        "<x xml:lang='en'/>",
        "<ns:x/>",
        "<x :value='data.v'/>",
        "<x xmlns:p='urn:p'><p:y/></x>",
        "<x value='&custom;'/>",
        "<?xml version='&custom;'?><x/>",
        "<x>\u{a0}</x>",
        "<x value='&#65;'/>",
        "<x>&#x20;</x>",
        "<x value='&#x26;'/>",
        "<x>not allowed</x>",
        "<x><![CDATA[note]]></x>",
        "<x><?task a?></x>",
        "<?task?><x/>",
        "<x/><?task?>",
        "<x/><y/>",
        "<x a='1' a='2'/>",
        "<x>",
        "<x text='unterminated/>",
    ] {
        let errors = parse_xml("file", source).unwrap_err();
        assert_eq!(errors[0].diag.kind.id(), "error-ui-xml", "{source}");
        assert!(errors[0].diag.detail.is_none());
        assert_eq!(errors[0].file, "file");
        assert!(
            errors[0]
                .range
                .as_ref()
                .is_some_and(|r| source.get(r.clone()).is_some())
        );
    }
    let nested = |n| format!("{}{}", "<x>".repeat(n), "</x>".repeat(n));
    let attributes = |n| {
        format!(
            "<x{}/>",
            (0..n).map(|i| format!(" a{i}='x'")).collect::<String>()
        )
    };
    let nodes = |n: usize| format!("<x>{}</x>", "<y/>".repeat(n - 1));
    let value = |s: &str| format!("<x a='{s}'/>");
    for (good, bad) in [
        (nested(32), nested(33)),
        (attributes(64), attributes(65)),
        (nodes(20_000), nodes(20_001)),
        (value(&"ü".repeat(2048)), value(&"a".repeat(4097))),
        (value(&"&lt;".repeat(1024)), value(&"&lt;".repeat(1025))),
        (
            format!("<x/>{}", " ".repeat(262144 - 4)),
            format!("<x/>{}", " ".repeat(262144 - 3)),
        ),
    ] {
        parse_xml("file", &good).unwrap();
        assert_eq!(
            parse_xml("file", &bad).unwrap_err()[0].diag.kind,
            DiagKind::UiLimit
        );
    }
    // A discarded comment still consumes one slot in the parser.
    let too_many = format!("<x>{}</x>", "<!--a-->".repeat(20_000));
    assert_eq!(
        parse_xml("file", &too_many).unwrap_err()[0].diag.kind,
        DiagKind::UiLimit
    );
}

#[test]
fn xml_ranges() {
    let source = "\u{feff}<?xml version='1.0'?>\n<!-- <!DOCTYPE x> &#32; → -->\n<x>\n<detail title='Ж' expr-title = \"abc &lt; d\" empty=''/>\n</x>";
    let doc = parse_xml("popup.xml", source).unwrap();
    assert_eq!(doc.children.len(), 1);
    let node = &doc.children[0];
    assert!(source[node.range.clone()].starts_with("<detail"));
    let attr = node.attr("expr-title").unwrap();
    assert_eq!(&source[attr.range.clone()], "abc &lt; d");
    assert_eq!(attr.value, "abc < d");
    assert!(node.attr("empty").unwrap().range.is_empty());
    let src = "<x title='&amp;&lt;&gt;&quot;&apos;: xmlns='><!-- a &b; --></x>";
    assert_eq!(
        parse_xml("file", src).unwrap().attrs[0].value,
        "&<>\"': xmlns="
    );
    let src = "<x>\n  <t title='Ж' @click='NEVER_ECHO'/>\n</x>";
    let err = &parse_xml("file", src).unwrap_err()[0];
    assert_eq!(err.location.line, 2);
    assert_eq!(err.location.col, 16);
    assert!(!format!("{err:?}").contains("NEVER_ECHO"));
    let code = fs::read_to_string("plugins/agent-limits/ui/components/account-row.xml").unwrap();
    let doc = parse_xml("popup.xml", &code).unwrap();
    assert_eq!(
        &code[doc.children[0].attr("expr-title").unwrap().range.clone()],
        "props.account.name"
    );
}

#[test]
fn registry_unique_and_reserved() {
    let names = REGISTRY.iter().map(|s| s.name).collect::<BTreeSet<_>>();
    assert_eq!(names.len(), REGISTRY.len());
    let ordinary = "column row card list scroll spacer divider text icon image value meter progress time badge skeleton detail button toggle checkbox segments select slider input stack action";
    let reserved = "grid tabs secret header slot";
    assert_eq!(
        names,
        ordinary
            .split_whitespace()
            .chain(reserved.split_whitespace())
            .collect()
    );
    for spec in REGISTRY.iter().chain(ROOTS) {
        let mut names = BTreeSet::new();
        assert_eq!(
            spec.reserved,
            reserved.split_whitespace().any(|name| name == spec.name)
        );
        assert_eq!(spec.since, (1, 0));
        for attr in spec.attrs {
            assert!(names.insert(attr.name));
            assert!(
                !["on-", "bind-", "expr-", "prop-"]
                    .iter()
                    .any(|p| attr.name.starts_with(p))
            );
            assert!(!DIRECTIVES.contains(&attr.name));
            assert!(!attr.required || attr.default.is_none());
            assert!(attr.default.is_none_or(|v| attr.accepts_literal(v)));
        }
        assert!(!names.contains("surface") && !names.contains("style"));
    }
    for (name, expected) in [
        ("window", &["format", "kind", "local", "local-types"][..]),
        ("component", &["format", "name", "props"][..]),
    ] {
        let root = root_element(name).unwrap();
        assert!(element(name).is_none());
        assert_eq!(
            root.attrs.iter().map(|a| a.name).collect::<Vec<_>>(),
            expected
        );
        assert!(root.accepts_count(1) && !root.accepts_count(2));
        assert!(root.events.is_empty());
    }
    for (alias, canonical) in [("action", "button"), ("stack", "column")] {
        let a = element(alias).unwrap();
        let b = element(canonical).unwrap();
        assert_eq!(a.canonical, b.name);
        assert_eq!(
            (a.attrs, a.events, a.children),
            (b.attrs, b.events, b.children)
        );
    }
    for icon in crate::theme::Icon::ALL {
        assert_eq!(
            theme_icon(icon.name()),
            (icon != crate::theme::Icon::Warning).then_some(icon)
        );
    }
    assert!(theme_icon("unknown").is_none());
}

#[test]
fn typed_metadata() {
    let scroll = element("scroll").unwrap();
    assert!(!scroll.accepts_count(0) && scroll.accepts_count(1) && !scroll.accepts_count(2));
    let detail = element("detail").unwrap();
    assert!(detail.accepts_count(0) && !detail.accepts_count(1));
    assert_eq!(detail.events, &["click"]);
    assert_eq!(detail.attr("tile").unwrap().ty, AttrType::Image);
    assert_eq!(detail.attr("selected").unwrap().ty, AttrType::Bool);
    assert!(detail.attr("title").unwrap().required);
    assert!(!detail.attr("secondary").unwrap().required);
    assert_eq!(detail.attr("title-id").unwrap().ty, AttrType::FluentId);
    assert_eq!(detail.attr("secondary-args").unwrap().ty, AttrType::Json);
    assert!(
        detail
            .attr("reset")
            .unwrap()
            .accepts_literal("2026-12-13T12:00:00Z")
    );
    assert!(!detail.attr("reset").unwrap().accepts_literal("noon"));
    for tag in ["detail", "progress", "meter"] {
        let amount = element(tag).unwrap().attr("amount").unwrap();
        assert!(amount.expr && amount.required);
        assert!(amount.accepts_literal("0") && amount.accepts_literal("100"));
        for value in ["-1", "101", "NaN", "inf", "1e9999"] {
            assert!(!amount.accepts_literal(value));
        }
        let level = element(tag).unwrap().attr("level").unwrap();
        assert!(level.accepts_literal("accent") && !level.accepts_literal("danger"));
    }
    for tag in [
        "toggle", "checkbox", "select", "segments", "slider", "input",
    ] {
        let el = element(tag).unwrap();
        assert!(el.attr("value").unwrap().bind);
        assert!(!el.events.contains(&"click"));
    }
    assert!(!element("segments").unwrap().attr("labels").unwrap().expr);
    assert!(
        !element("slider")
            .unwrap()
            .attr("step")
            .unwrap()
            .accepts_literal("0")
    );
    assert!(
        !element("card")
            .unwrap()
            .attr("gap")
            .unwrap()
            .accepts_literal("10px")
    );
    assert!(
        !element("button")
            .unwrap()
            .attr("variant")
            .unwrap()
            .accepts_literal("confirm")
    );
    assert!(element("text").unwrap().events.is_empty());
    assert!(element("text").unwrap().attr("gap").is_none());
}

#[test]
fn reference_markup_is_covered() {
    fn visit(node: &XNode, root: bool) {
        let spec = if root {
            root_element(&node.name)
        } else {
            element(&node.name)
        };
        let Some(spec) = spec else {
            assert!(matches!(node.name.as_str(), "account-row" | "limit"));
            assert!(node.children.is_empty());
            assert!(
                node.attrs
                    .iter()
                    .all(|a| a.name.starts_with("prop-") || DIRECTIVES.contains(&a.name.as_str()))
            );
            return;
        };
        assert!(!spec.reserved && spec.accepts_count(node.children.len()));
        for attr in &node.attrs {
            let name = &attr.name;
            if let Some(prop) = name.strip_prefix("expr-") {
                assert!(spec.attr(prop).unwrap().expr);
            } else if let Some(event) = name.strip_prefix("on-") {
                assert!(spec.events.contains(&event));
            } else if let Some(binding) = name.strip_prefix("bind-") {
                assert!(spec.attr(binding).unwrap().bind);
            } else if !DIRECTIVES.contains(&name.as_str()) {
                assert!(spec.attr(name).unwrap().accepts_literal(&attr.value));
            }
        }
        for child in &node.children {
            visit(child, false);
        }
    }
    let pkg = read_package(Path::new("plugins/agent-limits")).unwrap();
    let mut count = 0;
    for (file, bytes) in &pkg.files {
        if file.ends_with(".xml") {
            visit(
                &parse_xml(file, std::str::from_utf8(bytes).unwrap()).unwrap(),
                true,
            );
            count += 1;
        }
    }
    assert_eq!(count, 3);
}

#[test]
fn xsd_and_llms_up_to_date() {
    let dir = Path::new("plugins/schema");
    let update = std::env::var("UPDATE_SCHEMA").as_deref() == Ok("1");
    let files = schema_files();
    assert_eq!(files.len(), 5);
    for (name, contents) in files {
        if update {
            write(dir, name, &contents);
        }
        assert_eq!(
            contents,
            fs::read_to_string(dir.join(name))
                .unwrap()
                .replace("\r\n", "\n"),
            "{name} is stale"
        );
    }
    let schema = xsd();
    let doc = roxmltree::Document::parse(&schema).unwrap();
    let patterns = doc
        .descendants()
        .filter(|n| {
            n.has_tag_name("pattern") && n.parent().is_some_and(|p| p.has_tag_name("appinfo"))
        })
        .count();
    assert_eq!(patterns, 3);
    let tags = doc
        .descendants()
        .filter(|n| n.has_tag_name("element"))
        .filter_map(|n| n.attribute("name"))
        .collect::<BTreeSet<_>>();
    for spec in ROOTS.iter().chain(REGISTRY) {
        assert!(tags.contains(spec.name));
        assert!(reference_md().contains(&format!("`{}`", spec.name)));
        assert!(llms_txt().contains(&format!("`{}`", spec.name)));
    }
    let spec =
        include_str!("../../../../docs/superpowers/specs/2026-12-13-arcanix-plugin-ui-design.md");
    let spec = spec.replace("\r\n", "\n");
    let start = spec.find("| Vue | Arcanix | Meaning |").unwrap();
    let table = spec[start..].split("\n\n").next().unwrap();
    assert!(llms_txt().contains(table));
    assert_eq!(
        manifest_schema()["properties"]["ui"]["properties"]["format"]["const"],
        "1.0"
    );
    assert!(fixture_schema()["properties"]["data"].is_object());
    assert_eq!(
        fixture_schema()["properties"]["secret_presence"]["additionalProperties"]["type"],
        "boolean"
    );
}

#[test]
fn control_values_are_checked_as_a_group() {
    let accepts = |name: &str, v: serde_json::Value, p: serde_json::Value| {
        element(name)
            .unwrap()
            .accepts_control_value(&v, |key| p.get(key))
    };
    assert!(accepts("slider", json!(50), json!({})));
    for props in [
        json!({"min":51}),
        json!({"step":0}),
        json!({"max":25}),
        json!({"min":100,"max":100}),
        json!({"max":"100"}),
    ] {
        assert!(!accepts("slider", json!(50), props));
    }
    let valid = json!({"values":["a","b"],"labels":["first","second"]});
    assert!(accepts("segments", json!("a"), valid.clone()));
    assert!(!accepts("segments", json!("other"), valid));
    for props in [
        json!({"values":["a","a"],"labels":["first","second"]}),
        json!({"values":["a"],"labels":[]}),
        json!({"values":["a","b"],"labels":["first"]}),
    ] {
        assert!(!accepts("select", json!("a"), props));
    }
    assert!(accepts("input", json!("5"), json!({})));
    assert!(accepts("input", json!(5), json!({"type":"number"})));
    assert!(!accepts("input", json!("5"), json!({"type":"number"})));
    assert!(accepts("checkbox", json!(true), json!({})));
    assert!(!accepts("toggle", json!("true"), json!({})));
    assert!(!accepts("button", json!(true), json!({})));
}

#[test]
fn asset_rules_keep_paths_literal() {
    let pkg = read_package(Path::new("plugins/agent-limits")).unwrap();
    let tile = element("detail").unwrap().attr("tile").unwrap();
    assert!(tile.accepts_asset(&pkg.images, "claude", false));
    assert!(tile.accepts_asset(&pkg.images, "icons/claude.svg", true));
    assert!(!tile.accepts_asset(&pkg.images, "icons/claude.svg", false));
    assert!(!tile.accepts_value(&json!("icons/claude.svg")));
    assert!(!tile.accepts_asset(&pkg.images, "unknown", false));
    let icon = element("icon").unwrap().attr("name").unwrap();
    assert!(icon.accepts_asset(&pkg.images, "timer", false));
    assert!(!icon.accepts_asset(&pkg.images, "warning", false));
}

#[test]
fn xml_declaration_is_checked_before_the_document() {
    for declaration in [
        "<?xml version='bad'?>",
        "<?xml version='2.0'?>",
        "<?xml version='1.'?>",
        "<?xml version-extra='1.0'?>",
        "<?xml version='1.0'encoding='UTF-8'?>",
        "<?xml version='1.0' standalone='true'?>",
        "<?xml version='1.0' standalone='yes' standalone='no'?>",
        "<?xml version='1.0' standalone='no' encoding='UTF-8'?>",
        "<?xml version='1.0' encoding='8bit'?>",
        "<?xml version='1.0' encoding='UTF 8'?>",
        "<?xml version='1.0' standalone='yes' >",
        "<?xml encoding='UTF-8'?>",
        "<?xml version='1.0'?>\u{feff}",
        " <?xml version='1.0'?>",
    ] {
        let source = format!("{declaration}<window/>");
        let err = &parse_xml("ui/popup.xml", &source).unwrap_err()[0];
        assert_eq!(err.diag.kind, DiagKind::UiXml, "{declaration}");
        assert!(source.get(err.range.clone().unwrap()).is_some());
        assert!(err.diag.detail.is_none());
    }
    for declaration in [
        "<?xml version='1.0'?>",
        "<?xml version = \"1.1\" standalone = 'yes' ?>",
        "\u{feff}<?xml\r\nversion='1.0'\t encoding = 'UTF-8'\n standalone=\"no\"?>",
    ] {
        let source = format!("{declaration}\n<!-- legal -->\n<x value='Ж'/>");
        let node = parse_xml("ui/popup.xml", &source).unwrap();
        assert_eq!(&source[node.range], "<x value='Ж'/>");
        assert_eq!(&source[node.attrs[0].range.clone()], "Ж");
    }
    let source = "<?xml\nversion='1.0'?>\n<x @click='NEVER_ECHO'/>";
    let err = &parse_xml("ui/popup.xml", source).unwrap_err()[0];
    assert_eq!((err.location.line, err.location.col), (3, 4));
    assert!(!format!("{err:?}").contains("NEVER_ECHO"));
}

#[test]
fn schema_includes_component_directives_and_default_slider_bounds() {
    let source = xsd();
    let schema = roxmltree::Document::parse(&source).unwrap();
    let rules = |context| {
        schema
            .descendants()
            .find(|node| node.has_tag_name("rule") && node.attribute("context") == Some(context))
            .unwrap()
            .children()
            .filter_map(|node| node.attribute("test"))
            .collect::<Vec<_>>()
    };
    let structure = rules("*/*");
    for directive in ["if", "else-if", "for"] {
        assert!(
            structure
                .iter()
                .any(|test| test.contains(&format!("@{directive}[not(normalize-space())]"))),
            "missing nonempty directive check on arbitrary children: {directive}"
        );
    }
    let slider = rules("slider");
    let min = element("slider")
        .unwrap()
        .attr("min")
        .unwrap()
        .default
        .unwrap();
    let max = element("slider")
        .unwrap()
        .attr("max")
        .unwrap()
        .default
        .unwrap();
    let has_bound = |test: &str, bound, value| {
        test.contains(&format!("@expr-{bound}"))
            && test.contains(&format!("concat(@{bound}, substring('{value}'"))
    };
    assert!(
        slider
            .iter()
            .any(|test| has_bound(test, "min", min) && has_bound(test, "max", max))
    );
    assert!(
        slider
            .iter()
            .any(|test| test.contains("not(@value)") && has_bound(test, "min", min))
    );
    assert!(
        slider
            .iter()
            .any(|test| test.contains("not(@value)") && has_bound(test, "max", max))
    );
}
