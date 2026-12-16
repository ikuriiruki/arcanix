use super::*;
#[test]
fn every_section_builds_view() {
    let mut g = Gallery::default();
    for i in 0..PAGES.len() {
        let _ = g.update(Msg::Nav(i));
        let _ = g.view();
    }
}
#[test]
fn accent_drafts() {
    let mut g = Gallery::default();
    for s in [
        format!("#{}", "777777"),
        format!("#{}", "ffffff"),
        format!("#{}", "000000"),
        format!("#{}", "abc"),
        format!("#{}", "aaaaff00"),
    ] {
        let before = g.hex[1].clone();
        let _ = g.update(Msg::Hex(0, s.clone()));
        assert_eq!(g.hex[1], before);
        let _ = g.update(Msg::Submit(0));
        if s.len() == 7 {
            assert_eq!(g.hex[1], s.to_uppercase())
        } else {
            assert_eq!(g.hex[1], before)
        }
    }
}
#[test]
fn dialog_consent_and_isolation() {
    let mut g = Gallery::default();
    for m in [
        Msg::Dialog,
        Msg::Confirm,
        Msg::Nav(4),
        Msg::Set("material".into(), json!("mica")),
    ] {
        let _ = g.update(m);
    }
    assert_eq!(g.dialog, Some(false));
    assert_eq!(g.page, 0);
    assert_eq!(g.theme.value("material"), "acrylic");
    let _ = g.view();
    for m in [Msg::Agree, Msg::Confirm] {
        let _ = g.update(m);
    }
    assert!(g.dialog.is_none());
    let _ = g.update(Msg::Dialog);
    assert_eq!(g.dialog, Some(false));
    let _ = g.update(Msg::Key(Named::Escape));
    assert!(g.dialog.is_none());
}
#[test]
fn stale_dwm_callback() {
    let mut g = Gallery::default();
    let _ = g.update(Msg::Applied(0, true));
    assert!(g.theme.glass());
    let _ = g.update(Msg::Reset);
    let _ = g.update(Msg::Applied(0, false));
    assert!(g.theme.glass());
    let _ = g.update(Msg::Applied(g.generation, false));
    assert!(!g.theme.glass());
}
#[test]
fn editor_state() {
    use editor::Action::*;
    let mut g = Gallery::default();
    assert_eq!(PAGES.len(), 7);
    assert_eq!(PAGE_DEBUG, 6);
    let s = &mut g.editor;
    let l = &mut g.library;
    let d = tempfile::tempdir().unwrap();
    s.dir = Some(d.path().into());
    for k in ["accent", "menu.ring"] {
        s.update(Set(k.into(), json!("big")), l, &g.i18n);
        assert!(s.error.is_some());
        assert!(!s.changed(k))
    }
    s.update(Set("menu.ring".into(), json!(72)), l, &g.i18n);
    assert!(s.changed("menu.ring"));
    s.update(Reset("menu.ring".into()), l, &g.i18n);
    assert!(!s.changed("menu.ring"));
    s.update(Set("menu.ring".into(), json!(68)), l, &g.i18n);
    assert!(s.diff(l).tokens.is_empty());
    for id in ["CON", "arcanix", "../x"] {
        s.update(Id(id.into()), l, &g.i18n);
        s.update(Save, l, &g.i18n);
        assert!(s.error.is_some())
    }
    s.update(Id("demo".into()), l, &g.i18n);
    s.update(Set("menu.ring".into(), json!(72)), l, &g.i18n);
    s.update(Save, l, &g.i18n);
    assert!(s.error.is_none(), "{:?}", s.error);
    assert_eq!(l.patch("demo").unwrap().tokens.len(), 1);
    s.update(New("arcanix".into()), l, &g.i18n);
    s.update(Id("demo".into()), l, &g.i18n);
    s.update(Save, l, &g.i18n);
    assert!(s.error.is_some());
}
#[test]
fn editor_roundtrip() {
    use editor::Action::*;
    let mut g = Gallery::default();
    let s = &mut g.editor;
    let l = &mut g.library;
    let d = tempfile::tempdir().unwrap();
    s.dir = Some(d.path().join("themes"));
    s.update(Id("sample".into()), l, &g.i18n);
    s.update(Save, l, &g.i18n);
    let path = s.origin.clone().unwrap();
    std::fs::write(path.join("timer.svg"), ICONS[0]).unwrap();
    s.patch.icons.insert("timer".into(), "timer.svg".into());
    s.update(Id("copy".into()), l, &g.i18n);
    let output = d.path().join("copy").display().to_string();
    s.update(Export(output.clone()), l, &g.i18n);
    assert!(s.error.is_none(), "{:?}", s.error);
    s.update(Import(output), l, &g.i18n);
    assert!(s.error.is_none(), "{:?}", s.error);
    assert_eq!(l.load("copy").assets.overrides[0].1, ICONS[0].as_bytes());
}
#[test]
fn editor_view_every_group_and_preview() {
    let mut g = Gallery::default();
    g.page = PAGE_EDITOR;
    let _ = g.update(Msg::Edit(editor::Action::Set(
        "menu.ring".into(),
        json!(72),
    )));
    assert_eq!(g.editor.rendered.n("menu.ring"), 72.);
    assert_eq!(g.theme.n("menu.ring"), 68.);
    for group in editor::GROUPS {
        g.editor.group = group;
        for p in editor::PREVIEWS {
            g.editor.preview = p;
            let _ = g.view();
        }
    }
}

#[test]
fn editor_preview_is_inert() {
    use iced::{
        Event, Point, Rectangle, Size,
        advanced::{Layout, Shell, clipboard, layout, mouse, widget::Tree},
    };
    let g = Gallery::default();
    let t = &g.editor.rendered;
    let renderer = test_renderer(t);
    let bounds = Rectangle::with_size(Size::new(300., 100.));
    for inert in [false, true] {
        let child = mouse_area(Space::new().width(Fill).height(Fill)).on_press(Msg::Close);
        let mut el = layer(child.into(), t, inert);
        let mut tree = Tree::new(&el);
        let node = el.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, bounds.size()),
        );
        let mut messages = vec![];
        el.as_widget_mut().update(
            &mut tree,
            &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Layout::new(&node),
            mouse::Cursor::Available(Point::new(5., 5.)),
            &renderer,
            &mut clipboard::Null,
            &mut Shell::new(&mut messages),
            &bounds,
        );
        assert_eq!(messages.is_empty(), inert);
    }
}

#[test]
fn editor_gallery_render() {
    for lang in ["ru", "en"] {
        render_language(lang)
    }
}
fn render_language(lang: &str) {
    use iced::{
        Rectangle, Size,
        advanced::{
            Layout, layout, mouse,
            renderer::{Headless, Style},
            widget::Tree,
        },
    };
    let mut g = Gallery::default();
    g.switch_language(lang);
    g.theme = ArcanixTheme::from_loaded(
        &Library::scan(&[]).0.load("arcanix-light"),
        Default::default(),
    )
    .unwrap();
    let _ = g.update(Msg::Edit(editor::Action::Set(
        "menu.ring".into(),
        json!(72),
    )));
    let _ = g.update(Msg::Edit(editor::Action::Field(FieldPatch {
        key: "accent".into(),
        default: Some(json!(format!("#{}", "FFB893"))),
        ..Default::default()
    })));
    g.editor.preview = editor::Preview::Menu;
    g.hex.fill(g.theme.value("accent").as_str().unwrap().into());
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir(d.path().join("images")).unwrap();
    let path = d.path().join("images/photo.png");
    image::RgbaImage::from_pixel(120, 80, image::Rgba([90, 120, 150, 255]))
        .save(path)
        .unwrap();
    for i in 0..=PAGES.len() {
        g.page = i;
        if i == PAGES.len() {
            g.page = 3;
            let mut l = Library::scan(&[]).0.load("arcanix");
            let p:ThemePatch=serde_json::from_value(json!({"id":"photo","name":"Photo","formatVersion":2,"extends":"arcanix","backgrounds":{"example":{"type":"image","path":"images/photo.png","fit":"cover"}}})).unwrap();
            l.apply(&p, d.path()).unwrap();
            assert!(l.errors.is_empty());
            g.theme = ArcanixTheme::from_loaded(&l, Default::default()).unwrap();
        }
        let mut r = test_renderer(&g.theme);
        let bounds = Rectangle::with_size(Size::new(1280., 800.));
        let mut el = g.view();
        let mut tree = Tree::new(&el);
        let node = el.as_widget_mut().layout(
            &mut tree,
            &r,
            &layout::Limits::new(Size::ZERO, bounds.size()),
        );
        el.as_widget().draw(
            &tree,
            &mut r,
            &g.theme,
            &Style {
                text_color: g.theme.c("text.primary"),
            },
            Layout::new(&node),
            mouse::Cursor::Unavailable,
            &bounds,
        );
        let bytes = Headless::screenshot(&mut r, Size::new(1280, 800), 1., g.theme.backdrop());
        assert_eq!(bytes.len(), 1280 * 800 * 4);
        if std::env::var_os("ARCANIX_TEST_CAPTURE").is_some() {
            let img = image::RgbaImage::from_raw(1280, 800, bytes).unwrap();
            image::imageops::thumbnail(&img, 640, 400)
                .save(format!("target/test/gallery-{lang}-{i}.png"))
                .unwrap()
        }
    }
}
#[test]
fn editor_color_channels_and_groups() {
    let mut g = Gallery::default();
    for group in editor::GROUPS[..5].iter() {
        assert!(
            base()
                .tokens()
                .keys()
                .any(|k| editor::State::group_of(k) == *group)
        )
    }
    let _ = g.update(Msg::Edit(editor::Action::Channel(
        "surface.card".into(),
        3,
        128,
    )));
    assert_eq!(
        g.editor.rendered.file().tokens()["surface.card"],
        format!("#{}", "FFFFFF80")
    );
    let _ = g.update(Msg::Edit(editor::Action::Channel("accent".into(), 0, 17)));
    assert_eq!(
        g.editor.rendered.value("accent"),
        &json!(format!("#{}", "11CDFF"))
    );
}

fn fixture(extra: Value) -> (tempfile::TempDir, Gallery) {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("parent");
    std::fs::create_dir(&dir).unwrap();
    let mut p = json!({"id":"parent","name":"Parent","extends":"arcanix","formatVersion":2});
    p.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    std::fs::write(dir.join("theme.json"), p.to_string()).unwrap();
    let mut g = Gallery::default();
    g.library = Library::scan(&[d.path().into()]).0;
    g.editor.dir = Some(d.path().into());
    (d, g)
}
#[test]
fn editor_asset_warning() {
    use editor::Action::*;
    let (_d, mut g) = fixture(json!({"icons":{"timer":"missing.svg"}}));
    for a in [New("parent".into()), Set("menu.ring".into(), json!(73))] {
        let _ = g.edit(a);
    }
    assert!(g.editor.error.is_some());
    assert_eq!(g.editor.rendered.n("menu.ring"), 73.);
    let _ = g.edit(Save);
    assert!(g.library.patch("my-theme").is_some());
    let _ = g.edit(Open("parent".into()));
    let _ = g.edit(Set("menu.ring".into(), json!(74)));
    assert_eq!(g.editor.rendered.n("menu.ring"), 74.);
    let _ = g.edit(Save);
    assert!(g.editor.error.is_some());
    assert!(g.library.patch("parent").unwrap().tokens.is_empty())
}
#[test]
fn editor_numeric_diff() {
    let mut g = Gallery::default();
    for (k, v) in [
        ("menu.ring", json!(68.0_f32)),
        ("window.veil", json!(format!("#{}", "1b1c26"))),
    ] {
        let _ = g.edit(editor::Action::Set(k.into(), v));
        assert!(!g.editor.changed(k));
        assert!(g.editor.diff(&g.library).tokens.is_empty())
    }
}
#[test]
fn editor_cached_assets() {
    let (d, mut g) = fixture(json!({"icons":{"timer":"timer.svg"}}));
    std::fs::write(d.path().join("parent/timer.svg"), ICONS[0]).unwrap();
    let _ = g.edit(editor::Action::New("parent".into()));
    std::fs::write(d.path().join("parent/timer.svg"), "bad").unwrap();
    let _ = g.edit(editor::Action::Set("menu.ring".into(), json!(72)));
    assert_eq!(g.editor.rendered.n("menu.ring"), 72.);
    assert_eq!(g.editor.rendered.assets.overrides.len(), 1)
}
#[test]
fn editor_pending_fonts() {
    let (d, mut g) = fixture(json!({"fonts":{"body":"font.ttf"}}));
    std::fs::write(d.path().join("parent/font.ttf"), FONTS[1]).unwrap();
    let _ = g.edit(editor::Action::New("parent".into()));
    let again = g.edit(editor::Action::Set("menu.ring".into(), json!(72)));
    assert_eq!(again.units(), 0)
}
#[test]
fn editor_chain_export() {
    use editor::Action::*;
    let (d, mut g) = fixture(json!({"tokens":{"menu.ring":73},"icons":{"timer":"timer.svg"}}));
    std::fs::write(d.path().join("parent/timer.svg"), ICONS[0]).unwrap();
    let dest = tempfile::tempdir().unwrap();
    let path = d.path().join("bundle").display().to_string();
    let _ = g.edit(New("parent".into()));
    let _ = g.edit(Export(path.clone()));
    g.library = Library::scan(&[]).0;
    g.editor.dir = Some(dest.path().into());
    let _ = g.edit(Import(path.clone()));
    let a = g.library.load("my-theme");
    assert_eq!(a.file.tokens()["menu.ring"], 73);
    assert_eq!(a.assets.overrides.len(), 1);
    let _ = g.edit(Import(path));
    assert!(g.editor.error.is_some())
}
#[test]
fn editor_refuses_link() {
    let (d, mut g) = fixture(json!({}));
    let outside = tempfile::tempdir().unwrap();
    let p = d.path().join("my-theme");
    #[cfg(windows)]
    assert!(
        std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(&p)
            .arg(outside.path())
            .status()
            .expect("cmd mklink /J")
            .success(),
        "junction unavailable"
    );
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), &p).unwrap();
    std::fs::write(outside.path().join("theme.json"), "original").unwrap();
    g.editor.origin = Some(p);
    let _ = g.edit(editor::Action::Save);
    assert!(g.editor.error.is_some());
    assert_eq!(
        std::fs::read_to_string(outside.path().join("theme.json")).unwrap(),
        "original"
    )
}
#[test]
fn example_tokens() {
    assert!(base().tokens().keys().any(|k| k.starts_with("example.")))
}
#[test]
fn reset_start_theme() {
    let mut g = Gallery::default();
    g.theme =
        ArcanixTheme::from_loaded(&g.library.load("arcanix-light"), Default::default()).unwrap();
    g.theme.set_dwm_ok(true);
    let _ = g.update(Msg::Reset);
    assert!(g.theme.light() && g.theme.glass());
}

pub(super) fn test_renderer(t: &ArcanixTheme) -> iced::Renderer {
    use iced::{advanced::renderer::Headless, futures::FutureExt};
    <iced::Renderer as Headless>::new(t.font("body"), iced::Pixels(15.), Some("tiny-skia"))
        .now_or_never()
        .flatten()
        .expect("tiny-skia headless renderer")
}

#[test]
fn limit_caption_separator_spacing() {
    use iced::{
        Rectangle, Size,
        advanced::{
            Layout, layout,
            widget::{Id, Operation, Tree},
        },
    };
    struct Text(String);
    impl Operation for Text {
        fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
            visit(self);
        }
        fn text(&mut self, _: Option<&Id>, _: Rectangle, text: &str) {
            self.0.push_str(text);
        }
    }

    for (lang, captions) in [
        (
            "en",
            ["5h · resets in 25 minutes", "Week · resets in 5 hours"],
        ),
        (
            "ru",
            [
                "5\u{a0}ч · сброс через 25 мин",
                "Неделя · сброс через 5 часов",
            ],
        ),
    ] {
        let mut g = Gallery::default();
        g.switch_language(lang);
        let renderer = test_renderer(&g.theme);
        let mut el = g.examples(&g.theme);
        let mut tree = Tree::new(&el);
        let widget = el.as_widget_mut();
        let node = widget.layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, Size::new(1280., 800.)),
        );
        let mut text = Text(String::new());
        widget.operate(&mut tree, Layout::new(&node), &renderer, &mut text);
        // Ignore Fluent's bidi isolation marks, not the visible spaces.
        let visible = text.0.replace(['\u{2068}', '\u{2069}'], "");
        for expected in captions {
            assert!(visible.contains(expected), "{lang}: {visible:?}");
        }
    }
}

#[test]
fn card_image_corners() {
    use iced::{
        Rectangle, Size,
        advanced::{
            Layout, layout, mouse,
            renderer::{Headless, Style},
            widget::Tree,
        },
    };
    let t = ArcanixTheme::default();
    let mut r = test_renderer(&t);
    let bounds = Rectangle::with_size(Size::new(60., 60.));
    let el: El = iced::widget::image(iced::widget::image::Handle::from_rgba(
        60,
        60,
        vec![255; 60 * 60 * 4],
    ))
    .border_radius(15.)
    .into();
    let mut el = el;
    let mut tree = Tree::new(&el);
    let node = el.as_widget_mut().layout(
        &mut tree,
        &r,
        &layout::Limits::new(Size::ZERO, bounds.size()),
    );
    el.as_widget().draw(
        &tree,
        &mut r,
        &t,
        &Style {
            text_color: t.c("text.primary"),
        },
        Layout::new(&node),
        mouse::Cursor::Unavailable,
        &bounds,
    );
    let pixels = Headless::screenshot(&mut r, Size::new(60, 60), 1., t.backdrop());
    assert_eq!(pixels[(30 * 60 + 30) * 4], 255);
    assert_ne!(pixels[0], 255)
}

#[test]
fn editor_wash_keeps_assets() {
    use editor::Action::*;
    let (d, mut g) = fixture(json!({"icons":{"timer":"timer.svg"}}));
    let path = d.path().join("parent/timer.svg");
    std::fs::write(&path, ICONS[0]).unwrap();
    let _ = g.edit(Open("parent".into()));
    std::fs::write(path, "bad").unwrap();
    let _ = g.edit(Background(
        "card".into(),
        Some(orbit_settings::theme::Background::Washes {
            base: base().tokens()["window.veil"].as_str().unwrap().into(),
            layers: vec![],
        }),
    ));
    assert!(g.editor.error.is_none());
    assert_eq!(g.editor.rendered.assets.overrides.len(), 1)
}
#[test]
fn editor_multi_parent_budget() {
    use editor::Action::*;
    let (d, mut g) = fixture(json!({"tokens":{"menu.ring":75}}));
    let dir = d.path().join("second");
    std::fs::create_dir(&dir).unwrap();
    std::fs::write(dir.join("theme.json"),json!({"id":"second","name":"Second","formatVersion":2,"extends":"parent","tokens":{"menu.arc":86}}).to_string()).unwrap();
    g.library = Library::scan(&[d.path().into()]).0;
    let dest = tempfile::tempdir().unwrap();
    let package = d.path().join("bundle");
    let path = package.display().to_string();
    let _ = g.edit(New("second".into()));
    let _ = g.edit(Export(path.clone()));
    for id in ["second", "parent"] {
        std::fs::File::create(package.join("parents").join(id).join("unused"))
            .unwrap()
            .set_len(17 << 20)
            .unwrap()
    }
    g.library = Library::scan(&[]).0;
    g.editor.dir = Some(dest.path().into());
    let _ = g.edit(Import(path));
    assert!(g.editor.error.is_none(), "{:?}", g.editor.error);
    let a = g.library.load("my-theme");
    assert_eq!(a.file.tokens()["menu.ring"], 75);
    assert_eq!(a.file.tokens()["menu.arc"], 86)
}
#[test]
fn language_switch_keeps_state() {
    let mut g = Gallery::default();
    let _ = g.update(Msg::Language("ru".into()));
    g.hex[0] = "#abc".into();
    g.keyboard = Some(iced::widget::Id::new("hex0"));
    g.editor.error = Some(Diagnostic::new(DiagKind::FontLoad));
    let _ = g.update(Msg::Language("en".into()));
    assert_eq!(g.hex[0], "#abc");
    assert_eq!(g.keyboard, Some(iced::widget::Id::new("hex0")));
    assert!(
        g.i18n
            .diag(g.editor.error.as_ref().unwrap())
            .contains("font")
    );
    assert!(g.tr("window-title").contains("Gallery"));
}

#[test]
fn export_keeps_all_languages() {
    use editor::Action::*;
    let (d, mut g) = fixture(json!({"strings":{"ru":["ru.ftl"],"en":["en.ftl"]}}));
    let parent = d.path().join("parent");
    std::fs::write(parent.join("ru.ftl"), "field-accent = Родитель").unwrap();
    std::fs::write(parent.join("en.ftl"), "field-accent = Parent").unwrap();
    let child = d.path().join("child");
    std::fs::create_dir(&child).unwrap();
    std::fs::write(child.join("ru.ftl"), "field-material = Потомок").unwrap();
    std::fs::write(child.join("theme.json"),json!({"id":"child","name":"Child","extends":"parent","formatVersion":2,"strings":{"ru":["ru.ftl"]}}).to_string()).unwrap();
    g.library = Library::scan(&[d.path().into()]).0;
    let layers = g.library.load("child").assets.strings;
    assert_eq!(layers.iter().filter(|(_, s)| s.folder == parent).count(), 2);
    assert_eq!(layers.last().unwrap().1.folder, child);
    g.switch_language("en");
    let _ = g.edit(Open("child".into()));
    let path = d.path().join("bundle").display().to_string();
    let _ = g.edit(Export(path.clone()));
    assert!(g.editor.error.is_none(), "{:?}", g.editor.error);
    let dest = tempfile::tempdir().unwrap();
    g.library = Library::scan(&[]).0;
    g.editor.dir = Some(dest.path().into());
    let _ = g.edit(Import(path));
    assert!(g.editor.error.is_none(), "{:?}", g.editor.error);
    g.switch_language("ru");
    let a = g.library.load("child");
    let labels = g.i18n.with_theme(&a.assets);
    assert_eq!(labels.label(Some("field-accent"), ""), "Родитель");
    assert_eq!(labels.label(Some("field-material"), ""), "Потомок");
    assert_eq!(a.assets.strings.len(), 3);
}

#[test]
fn missing_translation_is_warning() {
    let (_d, g) = fixture(json!({"strings":{"ru":["missing.ftl"]}}));
    let a = g.library.load("parent");
    assert!(a.errors.is_empty());
    assert_eq!(a.assets.translation_warnings.len(), 1);
}

#[test]
fn title_follows_language() {
    let mut g = Gallery::default();
    let title = g.title();
    let _ = g.update(Msg::Language("ru".into()));
    assert_ne!(title, g.title());
    assert_eq!(settings_store::load_language(), "ru");
    let _ = g.edit(editor::Action::New("arcanix".into()));
    assert_eq!(g.editor.patch.name, g.tr("editor-new-name"));
    let _ = g.update(Msg::Dialog);
    let _ = g.update(Msg::Language("en".into()));
    assert_eq!(g.language, "ru");
    let _ = g.update(Msg::Cancel);
    let path = settings_store::config_root().unwrap().join("settings.json");
    std::fs::remove_file(&path).unwrap();
    std::fs::create_dir(path).unwrap();
    let _ = g.update(Msg::Language("en".into()));
    assert_eq!(g.title(), title);
    assert!(g.warning.is_some());
}

#[test]
fn translation_read_failure_blocks_copy_only() {
    let (dir, g) = fixture(json!({"strings":{"ru":["huge.ftl"]}}));
    let folder = dir.path().join("parent");
    std::fs::write(folder.join("huge.ftl"), vec![32; (512 << 10) + 1]).unwrap();
    let a = g.library.load("parent");
    assert!(a.errors.is_empty());
    assert_eq!(
        a.assets.translation_warnings[0].kind,
        DiagKind::ThemeStrings
    );
    let mut base = g.library.load("arcanix");
    let mut budget = Budget::capturing();
    assert!(
        base.apply_with_budget(g.library.patch("parent").unwrap(), &folder, &mut budget)
            .is_err()
    );
}

#[test]
fn limits_panel_keeps_six_columns_and_full_controls() {
    use iced::{
        Size,
        advanced::{layout, widget::Tree},
    };
    for theme in ["arcanix", "arcanix-light"] {
        let t = ArcanixTheme::from_loaded(&Library::scan(&[]).0.load(theme), Default::default())
            .unwrap();
        let renderer = test_renderer(&t);
        for lang in ["ru", "en"] {
            let l = Gallery::localise(lang);
            let mut el = limits_panel::panel(&t, &l, &Default::default());
            let mut tree = Tree::new(&el);
            let node = el.as_widget_mut().layout(
                &mut tree,
                &renderer,
                &layout::Limits::new(Size::ZERO, Size::new(380., 1200.)),
            );
            assert_eq!(node.size().width, 380.);
            let body = &node.children()[0];
            assert_eq!(body.bounds().x, 16.);
            assert_eq!(body.bounds().y, 16.);
            assert_eq!(body.size().width, 348.);
            assert_eq!(node.size().height, body.size().height + 32.);
            let [list, card, sort] = body.children() else {
                panic!("list, card and sort expected")
            };
            assert_eq!(list.children().len(), 4);
            let natural_width = |mut label: El<'_>| {
                let mut tree = Tree::new(&label);
                label
                    .as_widget_mut()
                    .layout(
                        &mut tree,
                        &renderer,
                        &layout::Limits::new(Size::ZERO, Size::new(1024., 128.)),
                    )
                    .size()
                    .width
            };
            for (row, (name, plan, amount)) in list.children().iter().zip([
                ("Codex", " · Plus", 0.),
                ("Claude", " · Pro", 10.),
                ("Antigravity", "", 98.),
                ("Copilot", " · Free", 100.),
            ]) {
                let content = &row.children()[0];
                assert_eq!(content.bounds().x, 6.);
                assert_eq!(content.size().width, 336.);
                let [tile, title, time, bar, percent, chevron] = content.children() else {
                    panic!("missing detail column")
                };
                assert_eq!(tile.size(), Size::new(24., 24.));
                assert!(title.size().width >= 95. && time.size().width >= 85.);
                assert_eq!(bar.size().width, 56.);
                assert_eq!(percent.size().width, 40.);
                assert_eq!(chevron.size().width, 14.);
                let full_name = natural_width(t.text("strong", name).into())
                    + natural_width(t.text("body", plan).into());
                assert!(
                    full_name <= title.size().width,
                    "{name}{plan}: {full_name} > {}",
                    title.size().width
                );
                let number = l.number("format-percent", amount, 0);
                let number_width = natural_width(
                    t.text("strong", &number)
                        .size(t.n("font.caption.size"))
                        .into(),
                );
                assert!(
                    number_width <= percent.size().width,
                    "{number}: {number_width} > 40"
                );
                assert_eq!(percent.children()[0].size().width, number_width);
                assert!(time.size().height <= 2. * t.n("font.body.size") * 1.3 + 0.1);
                for pair in content.children().windows(2) {
                    let before = pair[0].bounds();
                    assert!((pair[1].bounds().x - before.x - before.width - 4.).abs() < 0.01);
                }
            }
            assert!(card.bounds().y >= list.size().height + 6.);
            assert!(sort.bounds().y >= card.bounds().y + card.size().height + 6.);
            assert_eq!(sort.size().width, 348.);
            assert!(sort.size().height > 0.);
            assert!((sort.bounds().y + sort.size().height - body.size().height).abs() < 0.01);
        }
    }
}

#[test]
fn gallery_select_then_sort_preserves_the_account_and_both_limits() {
    use iced::{
        Event, Point, Rectangle, Size,
        advanced::{
            Layout, Shell, clipboard, layout, mouse,
            widget::{Id, Operation, Tree, operation::Focusable},
        },
    };
    #[derive(Default)]
    struct Capture {
        controls: Vec<(Id, Rectangle)>,
        text: Vec<String>,
    }
    impl Operation for Capture {
        fn traverse(&mut self, visit: &mut dyn FnMut(&mut dyn Operation)) {
            visit(self)
        }
        fn focusable(&mut self, id: Option<&Id>, b: Rectangle, _: &mut dyn Focusable) {
            self.controls.push((id.unwrap().clone(), b));
        }
        fn text(&mut self, _: Option<&Id>, _: Rectangle, text: &str) {
            self.text.push(text.to_owned());
        }
    }

    let mut g = Gallery::default();
    g.switch_language("ru");
    let renderer = test_renderer(&g.theme);
    let bounds = Rectangle::with_size(Size::new(1280., 1600.));
    let mut tree = Tree::empty();
    let remaining = ["Codex", "Claude", "Antigravity", "Copilot"];
    let mut used = remaining;
    used.reverse();
    for (order, account, amounts, click) in [
        (remaining, "Claude", [77., 10.], Some("Codex")),
        (remaining, "Codex", [0., 63.], Some("ex-sort")),
        (used, "Codex", [0., 63.], None),
    ] {
        let mut el = g.examples(&g.theme);
        tree.diff(&el);
        let widget = el.as_widget_mut();
        let node = widget.layout(
            &mut tree,
            &renderer,
            &layout::Limits::new(Size::ZERO, bounds.size()),
        );
        let mut capture = Capture::default();
        widget.operate(&mut tree, Layout::new(&node), &renderer, &mut capture);
        let controls = &capture.controls;
        for (index, id) in order
            .into_iter()
            .chain(["ex-sort", "ex-material"])
            .enumerate()
        {
            assert_eq!(controls[index].0, Id::new(id));
        }
        // Press controls expose just their id. The card exposes its real title and both values.
        assert!(capture.text.iter().any(|s| s == account));
        for v in amounts {
            assert!(
                capture
                    .text
                    .contains(&g.i18n.number("format-percent", v, 0))
            );
        }
        let Some(id) = click else { break };
        let b = controls.iter().find(|(k, _)| *k == Id::new(id)).unwrap().1;
        let cursor = mouse::Cursor::Available(Point::new(b.x + b.width * 0.75, b.center_y()));
        let mut messages = vec![];
        for event in [
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ] {
            widget.update(
                &mut tree,
                &Event::Mouse(event),
                Layout::new(&node),
                cursor,
                &renderer,
                &mut clipboard::Null,
                &mut Shell::new(&mut messages),
                &bounds,
            );
        }
        drop(el);
        assert_eq!(messages.len(), 1);
        let _ = g.update(messages.pop().unwrap());
    }
}
