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
        s.update(Set(k.into(), json!("big")), l);
        assert!(s.error.is_some());
        assert!(!s.changed(k))
    }
    s.update(Set("menu.ring".into(), json!(72)), l);
    assert!(s.changed("menu.ring"));
    s.update(Reset("menu.ring".into()), l);
    assert!(!s.changed("menu.ring"));
    s.update(Set("menu.ring".into(), json!(68)), l);
    assert!(s.diff(l).tokens.is_empty());
    for id in ["CON", "arcanix", "../x"] {
        s.update(Id(id.into()), l);
        s.update(Save, l);
        assert!(s.error.is_some())
    }
    s.update(Id("demo".into()), l);
    s.update(Set("menu.ring".into(), json!(72)), l);
    s.update(Save, l);
    assert!(s.error.is_none(), "{:?}", s.error);
    assert_eq!(l.patch("demo").unwrap().tokens.len(), 1);
    s.update(New("arcanix".into()), l);
    s.update(Id("demo".into()), l);
    s.update(Save, l);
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
    s.update(Id("sample".into()), l);
    s.update(Save, l);
    let path = s.origin.clone().unwrap();
    std::fs::write(path.join("timer.svg"), ICONS[0]).unwrap();
    s.patch.icons.insert("timer".into(), "timer.svg".into());
    s.update(Id("copy".into()), l);
    let output = d.path().join("copy").display().to_string();
    s.update(Export(output.clone()), l);
    assert!(s.error.is_none(), "{:?}", s.error);
    s.update(Import(output), l);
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
    use iced::{
        Rectangle, Size,
        advanced::{
            Layout, layout, mouse,
            renderer::{Headless, Style},
            widget::Tree,
        },
    };
    let mut g = Gallery::default();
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
                .save(format!("target/test/gallery-{i}.png"))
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

fn test_renderer(t: &ArcanixTheme) -> iced::Renderer {
    use iced::{advanced::renderer::Headless, futures::FutureExt};
    <iced::Renderer as Headless>::new(t.font("body"), iced::Pixels(15.), Some("tiny-skia"))
        .now_or_never()
        .flatten()
        .expect("tiny-skia headless renderer")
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
