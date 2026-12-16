use super::*;

#[test]
fn handler_grammar() {
    let mut exprs = Exprs::new();
    let roots = &["local", "data", "a"];
    let src = "local.a = 1; local.b = local.a + 1; action('x', a.id)";
    let handler = parse_handler(src, &mut exprs, roots).unwrap();
    assert_eq!(handler.assigns.len(), 2);
    let Some(EffectSpec::Action { id, args }) = handler.effect else {
        panic!()
    };
    assert_eq!(id, "x");
    assert_eq!(&src[exprs.references(args[0])[0].range.clone()], "a.id");
    for (s, code) in [
        ("action('x'); open('y')", "ui-handler-two-effects"),
        ("open('y'); local.a = 1", "ui-handler-effect-not-last"),
        ("data.x = 1", "ui-handler-assign-target"),
        ("local.a.b = 1", "ui-handler-assign-target"),
        ("action('x', a | upper)", "ui-expr-filter"),
        ("local.a = dta.n", "ui-expr-root"),
    ] {
        assert_eq!(
            parse_handler(s, &mut exprs, roots).unwrap_err().code,
            code,
            "{s}"
        );
    }
    let h = parse_handler("local.a = 'a;b'", &mut exprs, roots).unwrap();
    let settings = Settings::default();
    let ctx = EvalContext::new(&json!({}), &json!({}), &settings, &json!({})).unwrap();
    assert_eq!(
        exprs
            .eval(h.assigns[0].1, &ctx, &mut RenderBudget::default())
            .unwrap(),
        "a;b"
    );
}

#[test]
fn handler_delimiters_and_literals() {
    let mut exprs = Exprs::new();
    let roots = &["local", "data", "props"];
    let s = r#"local.a = "a\";,b"; action('id', 20 | level([50,20]), data.name | default('x,y'))"#;
    let h = parse_handler(s, &mut exprs, roots).unwrap();
    assert!(matches!(h.effect, Some(EffectSpec::Action { args, .. }) if args.len() == 2));
    assert!(
        matches!(parse_handler("open('edit')", &mut exprs, roots).unwrap().effect, Some(EffectSpec::Open { window }) if window == "edit")
    );
    for s in [
        "open(data.name)",
        "open('a', 1)",
        "action('id',)",
        "action('x' + 'y')",
        "action('y', [1)",
        "local.a == 1",
        "local.a = 'abc",
        "local.a = 1;; local.b = 2",
        "action('a') garbage",
    ] {
        assert!(parse_handler(s, &mut exprs, roots).is_err(), "{s}");
    }
}
