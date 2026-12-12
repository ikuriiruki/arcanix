use super::*;
use serde_json::json;
#[test]
fn settings() {
    let mut t = ArcanixTheme::default();
    assert_eq!(t.n("radius.window"), 22.);
    t.set("roundness", json!("round")).unwrap();
    assert_eq!(t.n("radius.button"), 999.);
    t.set("motion.speed", json!(10)).unwrap();
    assert_eq!(t.n("motion.speed"), 1.);
    t.set("accent", json!("#FF0000")).unwrap();
    assert_eq!(t.c("selection"), iced::Color::from_rgba(1., 0., 0., 0.17));
}
#[test]
fn contrast_all() {
    for i in 0..=255 {
        let a = iced::Color::from_rgb8(i, i, i);
        assert!(contrast(on_accent(a), a) >= 4.5);
    }
}
#[test]
fn bad_ref() {
    let mut v: Value = serde_json::from_str(DEFAULT_JSON).unwrap();
    v["tokens"]["accent"] = json!({"ref":"selection","alpha":1});
    assert!(parse(&v.to_string()).is_err());
}
fn patched(change: impl FnOnce(&mut Value)) -> Result<ThemeFile, String> {
    let mut raw: Value = serde_json::from_str(DEFAULT_JSON).unwrap();
    change(&mut raw);
    parse(&raw.to_string())
}
#[test]
fn builtin_is_valid() {
    parse(DEFAULT_JSON).unwrap();
}
#[test]
fn reject_duplicates() {
    let src = DEFAULT_JSON.replacen(
        "\"window.veil\":",
        "\"window.veil\": \"#010203\", \"window.veil\":",
        1,
    );
    assert!(parse(&src).is_err());
}
#[test]
fn rejects_bad_options() {
    for (k, v) in [
        ("missing", json!(2)),
        ("radius.window", json!("big")),
        ("accent", json!("#00000000")),
        ("motion.speed", json!(999)),
    ] {
        assert!(
            patched(|f| f["fields"][5]["options"][0]["tokens"][k] = v).is_err(),
            "{k}"
        )
    }
    assert!(
        patched(|f| f["fields"][1]["options"][0]["tokens"]["radius.window"] = json!(12)).is_err()
    );
}
#[test]
fn rejects_bad_references() {
    for v in [
        json!({"ref":"missing","alpha":1}),
        json!({"ref":"accent","alpha":1.1}),
        json!({"ref":"accent","alpha":1,"setting":"accent"}),
        json!({"setting":"missing"}),
    ] {
        assert!(patched(|f| f["tokens"]["selection"] = v).is_err())
    }
}
#[test]
fn bundle_before_refs() {
    let f =
        patched(|f| f["fields"][5]["options"][2]["tokens"]["accent"] = json!("#FF0000")).unwrap();
    let t = ArcanixTheme::from_file(f, ThemeSettings::new()).unwrap();
    assert_eq!(t.c("selection").g, 0.);
    assert_eq!(t.c("glow").r, 1.);
}
#[test]
fn dialog_fallback() {
    for (k, v) in [
        ("level.critical", json!("#282828")),
        ("text.primary", json!("#333333")),
        ("window.solid", json!("#19191900")),
        ("font.title.size", json!(1)),
    ] {
        let f = patched(|f| f["tokens"][k] = v).unwrap();
        let t = ArcanixTheme::from_file(f, ThemeSettings::new()).unwrap();
        assert_eq!(
            t.dialog_theme().tokens.values,
            ArcanixTheme::default().tokens.values
        )
    }
}
#[test]
fn materials() {
    let mut t = ArcanixTheme::default();
    assert_eq!(t.backdrop().a, 1.);
    t.set_dwm_ok(true);
    assert!((t.backdrop().a - 0.63).abs() < 0.001);
    t.set("material", json!("mica")).unwrap();
    assert!((t.backdrop().a - 0.73).abs() < 0.001);
    t.set("visibility.mica", json!(100)).unwrap();
    t.set("darkening", json!(50)).unwrap();
    assert_eq!(t.backdrop().a, 0.5)
}
#[test]
fn cached_icons() {
    let mut t = ArcanixTheme::default();
    let icons = t.icons.clone();
    for n in 0..100 {
        t.set("visibility.mica", json!(n)).unwrap();
        assert!(Arc::ptr_eq(&icons, &t.icons))
    }
    assert_eq!(icons.len(), 19);
    assert!(FONTS.iter().all(|f| f.starts_with(&[0, 1, 0, 0])))
}
#[test]
fn speed() {
    let mut t = ArcanixTheme::default();
    for (v, ms) in [(3., 73), (0.5, 440), (0.55, 220)] {
        t.set("motion.speed", json!(v)).unwrap();
        assert_eq!(t.duration("enter").as_millis(), ms)
    }
}
