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
fn patched(change: impl FnOnce(&mut Value)) -> Result<ThemeFile, Diagnostic> {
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
    assert_eq!(icons.len(), Icon::ALL.len());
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
#[test]
fn font_weights_setting() {
    let mut t = ArcanixTheme::default();
    assert_eq!(
        (t.n("font.body.weight"), t.n("font.title.weight")),
        (400., 600.)
    );
    assert_eq!(t.font("body").weight, iced::font::Weight::Normal);
    assert_eq!(t.font("strong").weight, iced::font::Weight::Semibold);
    t.set("font.weights", json!("light")).unwrap();
    assert_eq!(
        (t.n("font.body.weight"), t.n("font.title.weight")),
        (300., 500.)
    );
}
fn patch(v: Value) -> ThemePatch {
    let mut p = serde_json::json!({"formatVersion":2,"id":"x","name":"X","extends":"arcanix"});
    p.as_object_mut()
        .unwrap()
        .extend(v.as_object().unwrap().clone());
    serde_json::from_value(p).unwrap()
}
#[test]
fn merge_rules() {
    use serde_json::json as j;
    assert_eq!(
        merge(base(), &patch(j!({"tokens":{"menu.ring":72}})))
            .unwrap()
            .tokens()["menu.ring"],
        72
    );
    for k in ["accent", "radius.control", "nope", "menu.ring"] {
        assert!(merge(base(), &patch(j!({"tokens":{(k):"big"}}))).is_err())
    }
    for id in ["", "../x", "CON", "Arcanix", "arcanix", "com1"] {
        assert!(valid_id(id).is_err())
    }
    assert!(
        merge(
            base(),
            &patch(j!({"fields":[{"key":"darkening","default":200}]}))
        )
        .is_err()
    );
    assert!(
        merge(
            base(),
            &patch(j!({"fields":[{"key":"accent","presets":[]}]}))
        )
        .unwrap()
        .fields
        .iter()
        .find(|f| f.key == "accent")
        .unwrap()
        .presets
        .is_empty()
    );
}
#[test]
fn read_limits() {
    let d = tempfile::tempdir().unwrap();
    let mut b = Budget::new();
    for k in ["../x", "/x", "C:/x", "", "a/../../x"] {
        assert!(read_bounded(d.path(), k, 10, &mut b).is_err())
    }
    std::fs::write(d.path().join("x"), vec![0; 1 << 20]).unwrap();
    assert!(read_bounded(d.path(), "x", 5, &mut b).is_err());
    for i in 0..33 {
        assert_eq!(
            read_bounded(d.path(), "x", THEME_LIMIT, &mut b).is_ok(),
            i < 32
        )
    }
}
#[test]
fn library_chain() {
    let d = tempfile::tempdir().unwrap();
    for (id, parent, n) in [
        ("a", "arcanix", 72),
        ("b", "a", 0),
        ("c", "d", 2),
        ("d", "c", 3),
    ] {
        let dir = d.path().join(id);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("theme.json"),
            serde_json::to_vec(&patch(
                serde_json::json!({"id":id,"extends":parent,"tokens":{"menu.ring":n}}),
            ))
            .unwrap(),
        )
        .unwrap()
    }
    let (l, e) = Library::scan(&[d.path().into()]);
    assert!(e.is_empty());
    assert_eq!(l.load("b").file.id(), "a");
    assert!(l.load("c").errors[0].kind == DiagKind::ThemeCycle);
    assert_eq!(l.load("missing").file.id(), "arcanix");
}
#[test]
fn builtin_contrast() {
    for id in BUILTIN {
        let l = Library::scan(&[]).0.load(id);
        assert!(l.errors.is_empty());
        let mut t = ArcanixTheme::from_loaded(&l, Default::default()).unwrap();
        assert_eq!(t.light(), id == "arcanix-light");
        for dwm in [true, false] {
            t.set_dwm_ok(dwm);
            for mat in ["solid", "mica", "acrylic"] {
                t.set("material", mat.into()).unwrap();
                for p in t.field("accent").presets.clone() {
                    t.set("accent", p.value.into()).unwrap();
                    let bg = over(t.backdrop(), t.c("window.veil"));
                    let card = over(t.c("surface.card"), bg);
                    for b in [bg, card, over(t.c("surface.control"), bg)] {
                        for k in ["text.primary", "text.secondary"] {
                            assert!(contrast(t.c(k), b) >= 4.5, "{id} {dwm} {mat} {k}")
                        }
                    }
                    for k in ["level.ok", "level.warn", "level.critical"] {
                        assert!(contrast(t.c(k), card) >= 3., "{id} {mat} {k}")
                    }
                    let a = t.c("accent");
                    assert!(contrast(on_accent(a), a) >= 4.5)
                }
            }
        }
    }
}
#[test]
fn font_role_from_file() {
    let d = tempfile::tempdir().unwrap();
    let mut a = Assets::default();
    a.fonts.insert(
        "body".into(),
        Sourced {
            folder: d.path().into(),
            value: "f.ttf".into(),
        },
    );
    for data in [vec![1], vec![0; 5 << 20], FONTS[1].to_vec()] {
        std::fs::write(d.path().join("f.ttf"), &data).unwrap();
        let f = load_fonts(&a, &mut Budget::new());
        assert_eq!(f.families.contains_key("body"), data == FONTS[1]);
    }
}
#[test]
fn safe_svg_rules() {
    for body in [
        "<g id='a'><use href='#a'/><use href='#a'/></g>",
        "<g xmlns:xlink='http://www.w3.org/1999/xlink' xlink:href='data:text/plain,x'/>",
    ] {
        assert!(
            safe_svg(format!("<svg xmlns='http://www.w3.org/2000/svg'>{body}</svg>").as_bytes())
                .is_err()
        )
    }
    assert!(
        safe_svg(b"<!DOCTYPE svg [<!ENTITY x 'test'>]><svg xmlns='http://www.w3.org/2000/svg'/>")
            .is_err()
    );
    for s in ICONS {
        safe_svg(s.as_bytes()).unwrap()
    }
    for i in Icon::ALL {
        assert_eq!(Icon::from_name(i.name()), Some(i))
    }
    for x in [
        "<script/>",
        "<style/>",
        "<foreignObject/>",
        "<g onload='x'/>",
        "<use href='https://x'/>",
        "<g fill='url(http://x)'/>",
        "<h:script xmlns:h='x'/>",
    ] {
        assert!(
            safe_svg(format!("<svg xmlns='http://www.w3.org/2000/svg'>{x}</svg>").as_bytes())
                .is_err()
        )
    }
    assert!(safe_svg(&[255]).is_err())
}
#[test]
fn background_rules() {
    assert!(
        matches!(base().backgrounds["example"],Background::Washes{ref layers,..} if layers.len()==3)
    );
    for v in [
        serde_json::json!({"type":"solid","color":"bad"}),
        serde_json::json!({"type":"image","path":"../x","fit":"contain"}),
    ] {
        assert!(
            serde_json::from_value::<Background>(v)
                .unwrap()
                .validate()
                .is_err()
        )
    }
}
#[test]
fn theme_regressions() {
    let mut f: Value = serde_json::from_str(DEFAULT_JSON).unwrap();
    f["extends"] = "arcanix".into();
    assert!(parse(&f.to_string()).is_err());
    f["extends"] = Value::Null;
    f["formatVersion"] = 1.into();
    assert!(parse(&f.to_string()).is_err());
    for (token, key) in [("radius.control", "roundness"), ("accent", "accent")] {
        assert_eq!(
            free(base(), token).unwrap_err(),
            Diagnostic::new(DiagKind::TokenNotFree).arg("owner", key)
        )
    }
    let p = patch(
        serde_json::json!({"fields":[{"key":"roundness","default":"soft","options":{"soft":{"tokens":{"radius.control":3}}}}]}),
    );
    assert_eq!(
        ArcanixTheme::from_file(merge(base(), &p).unwrap(), Default::default())
            .unwrap()
            .n("radius.control"),
        3.
    );
    let mut bad = patch(serde_json::json!({"tokens":{"window.solid":"#ffffff"}}));
    bad.id = "arcanix-light".into();
    assert!(merge(base(), &bad).is_err());
}
#[test]
fn library_assets_and_chain() {
    let root = tempfile::tempdir().unwrap();
    let d = root.path();
    for (id, parent, token, n) in [
        ("a", "arcanix", "menu.ring", 72),
        ("b", "a", "menu.arc", 90),
    ] {
        let folder = d.join(id);
        std::fs::create_dir(&folder).unwrap();
        let p = patch(
            serde_json::json!({"id":id,"extends":parent,"tokens":{(token):n},"icons":{"timer":"timer.svg"}}),
        );
        std::fs::write(folder.join("theme.json"), serde_json::to_vec(&p).unwrap()).unwrap()
    }
    std::fs::write(d.join("a/timer.svg"), ICONS[0]).unwrap();
    std::fs::write(d.join("b/timer.svg"), "<script/>").unwrap();
    let (l, e) = Library::scan(&[d.into()]);
    assert!(e.is_empty());
    let x = l.load("b");
    assert!(x.errors[0].to_string().contains("timer"));
    assert_eq!(x.file.tokens["menu.ring"], 72);
    assert_eq!(x.file.tokens["menu.arc"], 90);
    assert_eq!(x.assets.icons["timer"].folder, d.join("a"));
    let mut a = l.load("a");
    a.apply(&patch(serde_json::json!({"extends":"a","backgrounds":{"card":{"type":"image","path":"bad.png","fit":"contain"}}})),&d.join("a")).unwrap();
    assert!(!a.errors.is_empty());
    assert_eq!(a.file.id(), "x");
}
#[test]
fn read_rejects_symlink_escape() {
    let d = tempfile::tempdir().unwrap();
    let folder = d.path().join("child");
    std::fs::create_dir(&folder).unwrap();
    let outside = d.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    std::fs::write(outside.join("x"), b"x").unwrap();
    let link = folder.join("icons");
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(&outside)
            .status()
            .expect("cmd mklink /J")
            .success(),
        "Не удалось создать junction"
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside, &link).unwrap();
    assert!(read_bounded(&folder, "icons/x", 100, &mut Budget::new()).is_err());
}
#[test]
fn image_limits() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("images")).unwrap();
    let b = Background::Image {
        path: "images/photo.png".into(),
        fit: Fit::Cover,
    };
    for w in [5000, 10] {
        image::RgbaImage::new(w, 10)
            .save(d.path().join("images/photo.png"))
            .unwrap();
        assert_eq!(b.load(d.path(), &mut Budget::new()).is_ok(), w == 10)
    }
    assert!(
        Background::Washes {
            base: "#FFFFFF".into(),
            layers: vec![(0., "#FFFFFF".into()); 7]
        }
        .validate()
        .is_err()
    )
}
#[test]
fn library_rejects_bad_folders() {
    let d = tempfile::tempdir().unwrap();
    for (folder, id) in [("arcanix", "arcanix"), ("X", "x"), ("y", "z")] {
        let dir = d.path().join(folder);
        std::fs::create_dir(&dir).unwrap();
        std::fs::write(
            dir.join("theme.json"),
            serde_json::to_vec(&patch(serde_json::json!({"id":id}))).unwrap(),
        )
        .unwrap()
    }
    let (l, e) = Library::scan(&[d.path().into()]);
    assert_eq!(e.len(), 3);
    assert_eq!(l.ids(), BUILTIN);
}

#[test]
fn invalid_field_keeps_valid_parent() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("child");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("theme.json"),serde_json::json!({"formatVersion":2,"id":"child","name":"Child","extends":"arcanix-light","fields":[{"key":"darkening","max":800}]}).to_string()).unwrap();
    let l = Library::scan(&[d.path().into()]).0.load("child");
    assert_eq!(l.file.id(), "arcanix-light");
    assert!(!l.errors.is_empty());
}

#[test]
fn review_merge() {
    use serde_json::json;
    for (k, v, owner) in [
        ("accent", json!("#FF0000"), "accent"),
        ("radius.control", json!(3), "roundness"),
    ] {
        assert!(
            merge(base(), &patch(json!({"tokens":{(k):v}})))
                .unwrap_err()
                .args
                .contains(&("owner", owner.into()))
        )
    }
    for options in [
        json!({"soft":{"tokens":{"menu.ring":72}}}),
        json!({"unknown":{"label":"x"}}),
    ] {
        assert!(
            merge(
                base(),
                &patch(json!({"fields":[{"key":"roundness","options":options}]}))
            )
            .is_err()
        )
    }
    let field = json!({"key":"extra","type":"enum","portable":false,"default":"x","label":"Extra","options":[{"label":"X","value":"x","tokens":{"menu.ring":72}}]});
    assert!(merge(base(), &patch(json!({"define":[field]}))).is_ok());
    for v in [
        json!({"define":[field,field]}),
        json!({"define":[field],"tokens":{"menu.ring":70}}),
    ] {
        assert!(merge(base(), &patch(v)).is_err())
    }
}
#[test]
fn folder_limit_and_self_cycle() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("x");
    std::fs::create_dir(&dir).unwrap();
    for i in 0..40 {
        std::fs::File::create(dir.join(i.to_string()))
            .unwrap()
            .set_len(1 << 20)
            .unwrap()
    }
    for parent in ["x", "arcanix-light"] {
        std::fs::write(
            dir.join("theme.json"),
            serde_json::to_vec(&patch(serde_json::json!({"extends":parent}))).unwrap(),
        )
        .unwrap();
        let a = Library::scan(&[d.path().into()]).0.load("x");
        assert!(!a.errors.is_empty());
        if parent == "x" {
            assert!(a.errors[0].to_string().contains("x → x"))
        } else {
            assert_eq!(a.file.id(), parent)
        }
    }
}
#[test]
fn hardlinks_rejected() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("file");
    std::fs::write(&p, b"x").unwrap();
    std::fs::hard_link(p, d.path().join("copy")).unwrap();
    assert!(read_bounded(d.path(), "copy", 8, &mut Budget::new()).is_err())
}
#[test]
fn image_folder_only() {
    assert!(
        Background::Image {
            path: "photo.png".into(),
            fit: Fit::Cover
        }
        .validate()
        .is_err()
    )
}
#[test]
fn draft_font_not_interned() {
    let mut a = Library::scan(&[]).0.load("arcanix");
    a.apply(
        &patch(serde_json::json!({"tokens":{"font.family":"UnsavedTestFont"}})),
        std::path::Path::new(""),
    )
    .unwrap();
    assert_eq!(
        ArcanixTheme::from_loaded(&a, Default::default())
            .unwrap()
            .font("body")
            .family,
        ArcanixTheme::default().font("body").family
    )
}
#[test]
fn structured_errors() {
    let e = merge(base(), &patch(serde_json::json!({"extends":"missing"}))).unwrap_err();
    assert!(e.kind == DiagKind::ParentMismatch && e.args[0].1 == "missing")
}
#[test]
fn restricted_codecs() {
    for name in ["rav1e", "exr", "tiff"] {
        assert!(!include_str!("../../Cargo.lock").contains(&format!("name = \"{name}\"")))
    }
}
#[test]
fn fade_uses_card() {
    use iced::widget::container::Catalog;
    let mut f = base().clone();
    f.backgrounds.insert(
        "card".into(),
        Background::Solid {
            color: "#AABBCC".into(),
        },
    );
    let a = ArcanixTheme::from_file(f, Default::default()).unwrap();
    assert_eq!(
        a.style(&Surface::Card).background,
        a.style(&Surface::Fade(1.)).background
    )
}

#[test]
fn root_stays_bound() {
    let d = tempfile::tempdir().unwrap();
    let mut b = Budget::new();
    let folder = d.path().join("theme");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("x"), "first").unwrap();
    read_bounded(&folder, "x", 16, &mut b).unwrap();
    let old = d.path().join("old");
    std::fs::rename(&folder, &old).unwrap();
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&folder)
            .arg(&old)
            .status()
            .expect("cmd mklink /J")
            .success(),
        "Не удалось создать junction"
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(&old, &folder).unwrap();
    assert!(read_bounded(&folder, "x", 16, &mut b).is_err());
}
#[cfg(target_os = "linux")]
#[test]
fn fifo_rejected() {
    let d = tempfile::tempdir().unwrap();
    assert!(
        std::process::Command::new("mkfifo")
            .arg(d.path().join("pipe"))
            .status()
            .unwrap()
            .success()
    );
    assert!(read_bounded(d.path(), "pipe", 16, &mut Budget::new()).is_err())
}
#[test]
fn settings_language_roundtrip() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(crate::settings_store::load_at(d.path()), "system");
    let path = d.path().join("settings.json");
    std::fs::write(&path, r#"{"unknown":17}"#).unwrap();
    crate::settings_store::save_at(d.path(), "ru").unwrap();
    assert_eq!(
        serde_json::from_slice::<Value>(&std::fs::read(path).unwrap()).unwrap()["unknown"],
        17
    );
    assert_eq!(crate::settings_store::load_at(d.path()), "ru");
}
#[test]
fn diag_kinds_for_existing_errors() {
    assert_eq!(valid_id("..").unwrap_err().kind, DiagKind::ThemeInvalidId);
    assert_eq!(
        Library::scan(&[]).0.load("missing").errors[0].kind,
        DiagKind::ThemeUnknownParent
    );
}

#[test]
fn label_id_patch_rules() {
    for (change, want) in [
        (
            serde_json::json!({"key":"accent","label":"field-accent"}),
            None,
        ),
        (
            serde_json::json!({"key":"accent","labelId":"other-id"}),
            Some("other-id"),
        ),
    ] {
        let f = merge(base(), &patch(serde_json::json!({"fields":[change]}))).unwrap();
        let accent = f.fields().iter().find(|f| f.key == "accent").unwrap();
        assert_eq!(accent.label_id.as_deref(), want);
        if want.is_some() {
            assert_eq!(accent.label, base().fields()[0].label)
        } else {
            assert_eq!(accent.label, "field-accent")
        }
    }
}
