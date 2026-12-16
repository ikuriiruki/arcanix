use super::*;
use serde_json::Value;

#[cfg(test)]
mod helpers {
    use super::*;
    pub const EXPR_ROOTS: &[&str] = &["data", "local", "props", "theme", "settings", "a"];
    pub fn eval(src: &str, data: Value) -> Result<Value, ExprError> {
        let mut exprs = Exprs::new();
        let id = exprs.compile(src, EXPR_ROOTS)?;
        let settings = Settings::default();
        let ctx = EvalContext::new(&data, &json!({}), &settings, &json!({})).unwrap();
        exprs.eval(id, &ctx, &mut RenderBudget::default())
    }
    pub fn reject(src: &str) -> ExprError {
        Exprs::new().compile(src, EXPR_ROOTS).unwrap_err()
    }
}
use helpers::*;

#[test]
fn expr_unknown_filter() {
    for s in [
        "a | upper",
        "a if true else data.name | upper",
        "a | default(data.name | upper)",
    ] {
        let e = reject(s);
        assert_eq!(e.code, "ui-expr-filter");
        assert_eq!(e.offset, s.find("upper"));
        assert_eq!(e.suggestion, None);
    }
}

#[test]
fn expr_unknown_root() {
    let e = reject("dta.x");
    assert_eq!(e.code, "ui-expr-root");
    assert_eq!(e.suggestion.as_deref(), Some("data"));
    assert_eq!(reject("data.items[typo]").code, "ui-expr-root");
    assert!(Exprs::new().compile("a.name", &["data"]).is_err());
}

#[test]
fn expr_strict_undefined() {
    for s in [
        "data.missing",
        "data.missing == none",
        "data.missing | length",
        "[data.missing]",
    ] {
        assert_eq!(
            eval(s, json!({})).unwrap_err().code,
            "ui-expr-undefined",
            "{s}"
        );
    }
    assert_eq!(
        eval("data.plan | default('')", json!({})).unwrap(),
        json!("")
    );
    assert_eq!(
        eval("data.flag | default(true)", json!({"flag":false})).unwrap(),
        false
    );
    assert_eq!(eval("false and data.missing", json!({})).unwrap(), false);
}

#[test]
fn expr_fuel() {
    let settings = Settings::default();
    let data = json!({"accounts": vec![json!({"n":1}); 1000]});
    let ctx = EvalContext::new(&data, &json!({}), &settings, &json!({})).unwrap();
    let mut exprs = Exprs::new();
    let id = exprs
        .compile("data.accounts | sort('n') | sort('n') | length", EXPR_ROOTS)
        .unwrap();
    let mut small = RenderBudget::limited(1000);
    let mut large = RenderBudget::default();
    assert_eq!(
        exprs.eval(id, &ctx, &mut small).unwrap_err().code,
        "ui-budget"
    );
    assert_eq!(exprs.eval(id, &ctx, &mut large).unwrap(), 1000);
    assert!(large.remaining() <= limits::RENDER_BUDGET - 20_000);
    let id = exprs.compile("1", EXPR_ROOTS).unwrap();
    let mut tiny = RenderBudget::limited(8);
    assert_eq!(exprs.eval(id, &ctx, &mut tiny).unwrap(), 1);
    assert!((0..10).any(|_| exprs.eval(id, &ctx, &mut tiny).is_err()));
    assert_eq!(exprs.eval(id, &ctx, &mut large).unwrap(), 1);
}

#[test]
fn filters_values() {
    for (s, want) in [
        ("77 | level([50,20])", json!("ok")),
        ("10 | level([50,20])", json!("critical")),
        ("35 | level([50,20])", json!("warn")),
        ("0.774 | percent(1) | round", json!(77)),
        ("0.77 | percent(max=1) | round(digits=0)", json!(77)),
        ("1.256 | round(2)", json!(1.26)),
        ("'ком' | length", json!(3)),
        ("data.n + 1", json!(4)),
        ("(data.n * 2) / 4", json!(1.5)),
    ] {
        assert_eq!(eval(s, json!({"n":3})).unwrap(), want, "{s}");
    }
    let data = json!({"rows":[{"n":3}, {"n":1,"id":"a"}, {"n":1,"id":"b"}]});
    assert_eq!(
        eval("data.rows | sort('n')", data).unwrap(),
        json!([{"n":1,"id":"a"}, {"n":1,"id":"b"}, {"n":3}])
    );
}

#[test]
fn expr_bounds_and_types() {
    assert_eq!(reject(&format!("data{}", ".x".repeat(32))).code, "ui-limit");
    assert_eq!(reject(&" ".repeat(1025)).code, "ui-limit");
    for s in [
        "1 / 0",
        "1 / 0 == 0",
        "0 | percent(0)",
        "'1' | percent",
        "true | round",
        "1 | round(999)",
        "1 | level([10,50])",
        "data.rows | sort('missing')",
        "data.rows | sort('nested')",
        "data.rows * 1001",
        "'x' * 4097 | length",
        "(data.s + data.s) | length",
    ] {
        assert!(
            eval(s, json!({"s":"x".repeat(3000), "rows":[{"nested":[]}]})).is_err(),
            "{s}"
        );
    }
}

#[test]
fn expr_settings_and_calls() {
    let fields = read_package(Path::new("plugins/agent-limits"))
        .unwrap()
        .manifest
        .fields;
    let settings =
        Settings::validate(&fields, Default::default(), [("token".into(), true)].into()).unwrap();
    let ctx = EvalContext::new(&json!({}), &json!({}), &settings, &json!({})).unwrap();
    let mut exprs = Exprs::with_fields(&fields);
    for s in [
        "settings.token",
        "settings['token']",
        "settings[data.name]",
        "settings",
        "settings | default('')",
        "[settings]",
        "settings.has(data.name)",
        "settings.has('unknown')",
        "data.method()",
        "data['method']()",
        "settings['has']('token')",
        "range(5)",
        "(data.x if true else data.y)()",
        "theme[data.name]",
        "props[data.name]",
        "local[data.name]",
    ] {
        assert!(exprs.compile(s, EXPR_ROOTS).is_err(), "{s}");
    }
    assert_eq!(
        exprs
            .compile("settings.token", EXPR_ROOTS)
            .unwrap_err()
            .code,
        "ui-secret"
    );
    for (s, want) in [
        ("settings.has('token')", json!(true)),
        ("settings['display']", json!("remaining")),
    ] {
        let id = exprs.compile(s, EXPR_ROOTS).unwrap();
        assert_eq!(
            exprs.eval(id, &ctx, &mut RenderBudget::default()).unwrap(),
            want
        );
    }
}

#[test]
fn expr_references_and_real_scope() {
    let settings = Settings::default();
    let mut ctx = EvalContext::new(
        &json!({"details":{"x":{"name":"A"}}}),
        &json!({"selected":"x"}),
        &settings,
        &json!({}),
    )
    .unwrap();
    ctx.bind("a", &json!({"name":"A"})).unwrap();
    ctx.bind("props", &json!({"record":{"name":"A"}})).unwrap();
    let mut exprs = Exprs::new();
    let s = "data.details[local.selected].name == props.record.name and a.name == 'A'";
    let id = exprs.compile(s, EXPR_ROOTS).unwrap();
    let refs = exprs.references(id);
    for path in [
        "data.details[local.selected].name",
        "local.selected",
        "props.record.name",
        "a.name",
    ] {
        assert!(
            refs.iter().any(|r| &s[r.range.clone()] == path),
            "{path}: {refs:?}"
        );
    }
    assert_eq!(
        exprs.eval(id, &ctx, &mut RenderBudget::default()).unwrap(),
        true
    );
}
#[test]
fn expr_reference_and_broken_packages() {
    fn visit(n: &XNode, arena: &mut Exprs) -> Result<(), ExprError> {
        for a in &n.attrs {
            let name = a.name.as_str();
            if name == "on-click" {
                parse_handler(&a.value, arena, EXPR_ROOTS)?;
            } else if name == "for" {
                arena.compile(a.value.split_once(" in ").unwrap().1, EXPR_ROOTS)?;
            } else if matches!(name, "if" | "key")
                || name.starts_with("expr-")
                || name.starts_with("prop-")
            {
                arena.compile(&a.value, EXPR_ROOTS)?;
            }
        }
        for child in &n.children {
            visit(child, arena)?;
        }
        Ok(())
    }
    for case in [
        "agent-limits",
        "broken/unknown-filter-unused-branch",
        "broken/secret-in-template",
        "broken/two-effects",
    ] {
        let path = Path::new("plugins").join(case);
        let files = read_package(&path).unwrap();
        let mut arena = Exprs::with_fields(&files.manifest.fields);
        for (file, bytes) in &files.files {
            if !file.ends_with(".xml") {
                continue;
            }
            let root = parse_xml(file, std::str::from_utf8(bytes).unwrap()).unwrap();
            let result = visit(&root, &mut arena);
            if case == "agent-limits" {
                result.unwrap();
            } else {
                let err = result.unwrap_err();
                assert_eq!(
                    err.code,
                    fs::read_to_string(path.join("expected.txt"))
                        .unwrap()
                        .trim()
                );
                assert_eq!(err.kind.id(), format!("error-{}", err.code));
            }
        }
    }
}

#[test]
fn expr_input_and_aggregate_limits() {
    let settings = Settings::default();
    let mut ctx = EvalContext::new(&json!({}), &json!({}), &settings, &json!({})).unwrap();
    assert!(ctx.bind("settings", &json!({})).is_err());
    assert!(
        ctx.bind("a", &json!(vec![0; limits::DATA_ARRAY + 1]))
            .is_err()
    );
    assert!(
        ctx.bind("a", &json!("a".repeat(limits::DATA_STRING + 1)))
            .is_err()
    );
    let data = json!({"rows": vec!["a".repeat(4_000); 70]});
    assert!(eval("[data.rows,data.rows] | length", data).is_err());
    assert_eq!(eval("'a' ~ 'b'", json!({})).unwrap(), "ab");
    assert!(eval("(data.a ~ data.a) | length", json!({"a":"x".repeat(3000)})).is_err());
    assert_eq!(eval("3 < data.n < 8", json!({"n":5})).unwrap(), true);
    assert_eq!(
        eval("{'id':data.n}", json!({"n":5})).unwrap(),
        json!({"id":5})
    );
    let mut budget = RenderBudget::default();
    budget.expand(limits::EXPANDED_DEPTH).unwrap();
    assert_eq!(
        budget.expand(limits::EXPANDED_DEPTH + 1).unwrap_err().code,
        "ui-budget"
    );
    budget.retain(limits::DATA_TOTAL).unwrap();
    assert!(budget.retain(1).is_err());
    budget.text(limits::OUTPUT_TEXT).unwrap();
    assert_eq!(budget.text_left(), 0);
    assert!(budget.text(1).is_err());
}

#[test]
fn expr_concurrent_budgets_are_isolated() {
    let mut arena = Exprs::new();
    let id = arena
        .compile("data.rows | sort('id') | length", EXPR_ROOTS)
        .unwrap();
    let settings = Settings::default();
    let data = json!({"rows": vec![json!({"id":"x"});100]});
    let ctx = EvalContext::new(&data, &json!({}), &settings, &json!({})).unwrap();
    std::thread::scope(|s| {
        let a = s.spawn(|| arena.eval(id, &ctx, &mut RenderBudget::limited(200)));
        let b = s.spawn(|| arena.eval(id, &ctx, &mut RenderBudget::default()));
        assert_eq!(a.join().unwrap().unwrap_err().code, "ui-budget");
        assert_eq!(b.join().unwrap().unwrap(), 100);
    });
}

#[test]
fn expr_membership_checks_substring_operand_types() {
    let data = json!({"word":"cat", "digit":"2", "list":[2]});
    for src in [
        "2 in data.digit",
        "2 not in data.digit",
        "1 < 2 in data.digit",
        "1 < 2 not in data.digit",
        "2 in data.digit == '2'",
        "2 not in data.digit == '2'",
    ] {
        assert_eq!(
            eval(src, data.clone()).unwrap_err().code,
            "ui-expr-value",
            "{src}"
        );
    }
    for (src, want) in [
        ("'at' in data.word", true),
        ("'dog' not in data.word", true),
        ("'at' in data.word == 'cat'", true),
        ("'dog' not in data.word == 'cat'", true),
        ("'d' in data.word == data.missing", false),
        ("2 in data.list", true),
        ("'digit' in data", true),
        ("'x' not in data", true),
        ("'at' in data.word != ('z' not in data.word == 'cat')", true),
    ] {
        assert_eq!(eval(src, data.clone()).unwrap(), want, "{src}");
    }
}

#[test]
fn expr_map_requires_unique_decoded_keys() {
    for s in ["{'a':0, 'a':1}", r#"{'a':0, '\u0061':1}"#] {
        let issue = reject(s);
        assert_eq!(issue.code, "ui-expr-value");
        assert_eq!(issue.offset, s.rfind(", ").map(|i| i + 2));
    }
    assert_eq!(
        eval(r#"{'a':0, '\u0062':1}"#, json!({})).unwrap(),
        json!({"a":0,"b":1})
    );
}
