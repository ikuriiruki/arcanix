use super::*;
use crate::theme::DiagKind;
fn local(tag: &str) -> Localiser {
    Localiser::new(tag, &[], &PackSet::builtin())
}
fn clean(s: String) -> String {
    s.replace(['\u{2068}', '\u{2069}'], "")
}
#[test]
fn chain_selection() {
    let available = ["ru", "en", "pt", "zh-Hant", "de-DE"].map(|s| s.parse().unwrap());
    for (os, want) in [
        ("pt-BR", "pt"),
        ("zh-Hant-TW", "zh-Hant"),
        ("RU", "ru"),
        ("de-AT", "en"),
        ("", "en"),
    ] {
        assert_eq!(
            chain_for("system", &[os.into()], &available)[0].to_string(),
            want
        )
    }
}
#[test]
fn plural_forms_ru_en() {
    for (n, form) in [
        (0., "минут"),
        (1., "минуту"),
        (2., "минуты"),
        (5., "минут"),
        (11., "минут"),
        (12., "минут"),
        (13., "минут"),
        (14., "минут"),
        (21., "минуту"),
        (22., "минуты"),
        (25., "минут"),
        (101., "минуту"),
        (111., "минут"),
        (1.5, "минуты"),
    ] {
        for lang in ["ru", "en"] {
            let l = local(lang);
            let s = clean(l.t(
                "ago-minutes",
                &[
                    ("n", Arg::N(n)),
                    ("display", Arg::S(l.n(n, u8::from(n == 1.5)))),
                ],
            ));
            if n == 1.5 && lang == "ru" {
                assert_eq!(s, "1,5 минуты назад")
            }
            assert_eq!(
                s.split_whitespace().nth(1).unwrap(),
                if lang == "ru" {
                    form
                } else if n == 1. {
                    "minute"
                } else {
                    "minutes"
                }
            );
        }
    }
}
#[test]
fn duration_ago_until() {
    let ru = local("ru");
    let en = local("en");
    assert_eq!(ru.n(-1234.5, 1), "-1\u{a0}234,5");
    assert_eq!(en.n(1234567.891, 2), "1,234,567.89");
    assert_eq!(
        clean(en.duration(Duration::from_secs(27840 * 60))),
        "19d 8h"
    );
    assert_eq!(
        clean(ru.duration(Duration::from_secs(335 * 60))),
        "5 ч 35 мин"
    );
    assert_eq!(clean(ru.ago(Duration::ZERO)), "< 1 мин назад");
    assert_eq!(
        clean(ru.until(Duration::from_secs(25 * 60))),
        "через 25 мин"
    );
}
#[test]
fn builtin_strict() {
    assert_eq!(
        packs::schema(include_str!("ru.ftl")),
        packs::schema(include_str!("en.ftl"))
    );
}
#[test]
fn untrusted_rejects() {
    for s in [
        "{ NUMBER($n) }",
        "{ 1234567890123 }",
        "{ $unknown }",
        "{ unknown }",
        "{ 5 ->\n *[other] bad\n }",
    ] {
        let (r, bad) = packs::filter(&format!("nav-menu = {s}\nnav-editor = OK"), false);
        assert!(bad);
        assert_eq!(r.entries().count(), 1);
    }
    for s in ["{".repeat(10000), "x".repeat(4097), "\n".repeat(10001)] {
        assert!(packs::filter(&s, false).1)
    }
}
#[test]
fn unavailable_selection() {
    let l = Localiser::new("de-DE", &["ru".into()], &PackSet::builtin());
    assert_eq!(l.tag().to_string(), "ru");
    assert_eq!(l.warnings[0].kind, DiagKind::LanguageUnavailable);
}

#[test]
fn format_error_falls_through() {
    let l = local("en");
    for _ in 0..2 {
        assert_eq!(l.t("ago-minutes", &[]), "ago-minutes");
    }
    assert_eq!(l.runtime_warnings().len(), 1);
}
#[test]
fn pack_tag_rules() {
    for (folder, tag, ok) in [
        ("de_DE", "de-DE", true),
        ("en", "en", false),
        ("de", "con", false),
        ("de", "abcdefghijklmnopqrstuvwxyzabcdefghijk", false),
        ("RU", "ru", false),
        ("en-XA", "en-XA", false),
        ("de", "fr", false),
        ("ru-RU", "ru-RU", true),
        ("system", "system", false),
        ("de-u-co-phonebk", "de-u-co-phonebk", false),
    ] {
        let root = tempfile::tempdir().unwrap();
        let dir = root.path().join(folder);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("language.json"),
            serde_json::json!({"formatVersion":1,"name":"Test","tag":tag}).to_string(),
        )
        .unwrap();
        let packs = PackSet::scan(root.path());
        assert_eq!(packs.tags().len() == 3, ok, "{folder}");
        if !ok {
            let l = Localiser::new("en", &[], &packs);
            assert_eq!(l.warnings[0].kind, DiagKind::PackTag);
            assert!(l.warnings[0].args.contains(&("tag", tag.to_string())))
        }
    }
}

#[test]
fn pack_limits() {
    let root = tempfile::tempdir().unwrap();
    let dir = root.path().join("de");
    std::fs::create_dir(&dir).unwrap();
    let valid = r#"{"formatVersion":1,"tag":"de","name":"Deutsch"}"#;
    for (file, size) in [
        ("language.json", 65537),
        ("a.ftl", (512 << 10) + 1),
        ("unknown", 4 << 20),
    ] {
        std::fs::write(dir.join("language.json"), valid).unwrap();
        std::fs::write(dir.join(file), vec![b' '; size]).unwrap();
        assert_eq!(PackSet::scan(root.path()).tags().len(), 2);
        assert_eq!(
            Localiser::new("en", &[], &PackSet::scan(root.path())).warnings[0].kind,
            DiagKind::PackLimit
        );
        std::fs::remove_file(dir.join(file)).unwrap();
    }
    for n in 0..64 {
        std::fs::write(dir.join(n.to_string()), "").unwrap()
    }
    assert_eq!(PackSet::scan(root.path()).tags().len(), 2);
}
#[test]
fn pack_chain() {
    let root = tempfile::tempdir().unwrap();
    for (tag, parent) in [("fr", "de"), ("de", "fr"), ("pl", "it")] {
        let dir = root.path().join(tag);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("language.json"),
            serde_json::json!({"formatVersion":1,"name":tag,"tag":tag,"extends":parent})
                .to_string(),
        )
        .unwrap();
    }
    assert_eq!(PackSet::scan(root.path()).tags().len(), 2);
    let l = Localiser::new("en", &[], &PackSet::scan(root.path()));
    assert_eq!(l.warnings.len(), 3);
    assert!(l.warnings.iter().all(|d| d.kind == DiagKind::PackChain));
}
#[test]
fn local_references() {
    let (r, bad) = packs::filter(
        "-brand = Brand\nnav-menu = { -brand }\nnav-controls = { nav-menu }",
        false,
    );
    assert!(!bad);
    assert_eq!(r.entries().count(), 3);
}

#[test]
fn cross_file_reference() {
    let root = tempfile::tempdir().unwrap();
    let p = root.path().join("de");
    std::fs::create_dir(&p).unwrap();
    std::fs::write(
        p.join("language.json"),
        r#"{"formatVersion":1,"tag":"de","name":"Deutsch"}"#,
    )
    .unwrap();
    std::fs::write(p.join("a.ftl"), "nav-menu = { -brand }").unwrap();
    std::fs::write(p.join("b.ftl"), "-brand = Marke").unwrap();
    let l = Localiser::new("de", &[], &PackSet::scan(root.path()));
    assert_eq!(clean(l.t("nav-menu", &[])), "Marke");
}
#[test]
fn pseudo_arguments() {
    let l = local("en-XA");
    let s = l.t(
        "error-theme-invalid-id",
        &[("id", Arg::S("example".into()))],
    );
    assert!(s.starts_with("[!!") && s.ends_with("!!]"));
    assert_eq!(s.matches("example").count(), 1);
}

fn pack(root: &std::path::Path, t: &str, parent: &str, src: &str) -> std::path::PathBuf {
    let dir = root.join(t);
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(
        dir.join("language.json"),
        serde_json::json!({"formatVersion":1,"name":t,"tag":t,"extends":parent}).to_string(),
    )
    .unwrap();
    std::fs::write(dir.join("a.ftl"), src).unwrap();
    dir
}
#[test]
fn expansion_limit() {
    let root = tempfile::tempdir().unwrap();
    pack(
        root.path(),
        "de",
        "en",
        &format!(
            "-big ={}\nnav-foundations = {}",
            format!("\n    {}", "x".repeat(4090)).repeat(127),
            "{ -big }".repeat(99)
        ),
    );
    let l = Localiser::new("de", &[], &PackSet::scan(root.path()));
    assert!(!l.warnings.is_empty());
    let start = std::time::Instant::now();
    for _ in 0..100 {
        assert_eq!(l.t("nav-foundations", &[]), "Foundations")
    }
    assert!(start.elapsed() < Duration::from_millis(100));
}
#[test]
fn inherited_reference() {
    let root = tempfile::tempdir().unwrap();
    pack(root.path(), "sr-Latn-RS", "en", "nav-menu = { -brand }");
    pack(root.path(), "sr-Latn", "de", "");
    pack(root.path(), "de", "en", "-brand = Marke");
    let l = Localiser::new("sr-Latn-RS", &[], &PackSet::scan(root.path()));
    assert_eq!(clean(l.t("nav-menu", &[])), "Marke");
}
#[test]
fn dropped_reference_falls_through() {
    let root = tempfile::tempdir().unwrap();
    pack(
        root.path(),
        "de",
        "en",
        "nav-menu = { nav-x }\nnav-x = { NUMBER($oops) }",
    );
    let l = Localiser::new("de", &[], &PackSet::scan(root.path()));
    for _ in 0..2 {
        assert_eq!(l.t("nav-menu", &[]), "Radial menu")
    }
    assert_eq!(l.runtime_warnings().len(), 1);
    assert!(format!("{:?}", l.runtime_warnings()).contains("a.ftl"));
}
#[test]
fn theme_strings_plain_only() {
    let (r, bad) = packs::filter(
        "-brand = Brand\nnav-menu = { -brand }\nnav-editor = { nav-menu }\nago-days = { $n ->\n *[other] test\n }\nplain = Good",
        true,
    );
    assert!(bad);
    assert_eq!(r.entries().count(), 1)
}
#[test]
fn time_thresholds() {
    let l = local("en");
    assert_eq!(l.duration(Duration::from_secs(59)), "< 1 min");
    for (m, s) in [(59, "59 minutes"), (60, "1 hour"), (1440, "1 day")] {
        let d = Duration::from_secs(m * 60);
        assert_eq!(clean(l.ago(d)), format!("{s} ago"));
        assert_eq!(clean(l.until(d)), format!("in {s}"))
    }
}
#[test]
fn pack_total_and_links() {
    for mode in 0..3 {
        let root = tempfile::tempdir().unwrap();
        let dir = pack(root.path(), "de", "en", "");
        match mode {
            0 => {
                for n in 0..8 {
                    std::fs::write(dir.join(format!("{n}.ftl")), vec![32; 512 << 10]).unwrap()
                }
            }
            1 => std::fs::hard_link(dir.join("a.ftl"), dir.join("b.ftl")).unwrap(),
            _ => {
                for n in 0..63 {
                    std::fs::create_dir(dir.join(n.to_string())).unwrap()
                }
            }
        }
        assert_eq!(PackSet::scan(root.path()).tags().len(), 2)
    }
}
#[test]
fn chain_depth() {
    let root = tempfile::tempdir().unwrap();
    let mut parent = "en";
    for t in ["de", "fr", "pl", "it", "es", "nl", "pt", "sv", "fi"] {
        pack(root.path(), t, parent, "");
        parent = t
    }
    assert_eq!(PackSet::scan(root.path()).tags().len(), 10)
}

#[test]
fn theme_label_lookup_order() {
    let l = local("ru");
    let mut a = crate::theme::Assets::default();
    for (tag, src) in [
        ("en", "nav-menu = english\ncustom = Child"),
        ("ru", "base = Base\nother = Old"),
        ("ru", "other = New"),
    ] {
        a.translations
            .push((tag.into(), std::sync::Arc::new(theme_resource(src).0)))
    }
    let labels = l.with_theme(&a);
    for (id, want) in [
        ("other", "New"),
        ("base", "Base"),
        ("nav-menu", "Круговое меню"),
        ("custom", "Child"),
        ("missing", "Literal"),
    ] {
        assert_eq!(labels.label(Some(id), "Literal"), want)
    }
}
#[test]
fn nesting_boundary_and_plain_parentheses() {
    for depth in [4, 5] {
        let src = format!(
            "ago-minutes = {}ok{}",
            "{ $n ->\n *[other] ".repeat(depth),
            "\n }".repeat(depth)
        );
        assert_eq!(packs::filter(&src, false).1, depth == 5, "{src}")
    }
    let src = "ago-minutes = { $n ->\n *[other] :((((((\n }";
    assert!(!packs::filter(src, false).1)
}
#[test]
fn invalid_manifest_fields() {
    for overrides in [
        serde_json::json!({"name":"x".repeat(65)}),
        serde_json::json!({"name":"\u{202e}"}),
        serde_json::json!({"decimal":"1"}),
        serde_json::json!({"decimal":".","group":"."}),
    ] {
        let root = tempfile::tempdir().unwrap();
        let dir = pack(root.path(), "de", "en", "");
        let mut m = serde_json::json!({"name":"Deutsch","tag":"de","formatVersion":1});
        m.as_object_mut()
            .unwrap()
            .extend(overrides.as_object().unwrap().clone());
        std::fs::write(dir.join("language.json"), m.to_string()).unwrap();
        let l = Localiser::new("en", &[], &PackSet::scan(root.path()));
        assert_eq!(l.warnings[0].kind, DiagKind::PackManifest)
    }
}
#[test]
fn pack_subfolders() {
    let root = tempfile::tempdir().unwrap();
    let dir = pack(root.path(), "de", "en", "");
    let sub = dir.join("sub");
    std::fs::create_dir(&sub).unwrap();
    std::fs::write(sub.join("sub.ftl"), "nav-menu = Hidden").unwrap();
    let l = Localiser::new("de", &[], &PackSet::scan(root.path()));
    assert_eq!(l.t("nav-menu", &[]), "Radial menu");
    let outside = tempfile::tempdir().unwrap();
    let link = dir.join("link");
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(outside.path())
            .status()
            .unwrap()
            .success()
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), &link).unwrap();
    assert_eq!(PackSet::scan(root.path()).tags().len(), 2)
}
#[test]
fn combined_diagnostics_per_pack() {
    let root = tempfile::tempdir().unwrap();
    let bad = (0..100)
        .map(|i| format!("bad-{i} = {{ UNKNOWN() }}\n"))
        .collect::<String>();
    pack(
        root.path(),
        "de",
        "fr",
        &format!("{bad}nav-menu = {{ bad-0 }}"),
    );
    pack(root.path(), "fr", "en", &bad);
    let l = Localiser::new("de", &[], &PackSet::scan(root.path()));
    assert_eq!(l.warnings.len(), 200);
    assert_eq!(l.t("nav-menu", &[]), "Radial menu");
    assert!(l.runtime_warnings().is_empty())
}

#[test]
fn expansion_across_levels_and_cycles() {
    let root = tempfile::tempdir().unwrap();
    pack(
        root.path(),
        "fr",
        "en",
        &format!("-brand = {}", "x".repeat(2200)),
    );
    pack(
        root.path(),
        "de",
        "fr",
        "nav-menu = { -brand }{ -brand }\nnav-controls = { nav-debug }\nnav-debug = { nav-controls }\nnav-editor = { nav-foundations }",
    );
    let l = Localiser::new("de", &[], &PackSet::scan(root.path()));
    assert_eq!(l.warnings.len(), 3);
    assert_eq!(l.t("nav-menu", &[]), "Radial menu");
    assert_eq!(clean(l.t("nav-editor", &[])), "Foundations");
    assert!(l.runtime_warnings().is_empty())
}
