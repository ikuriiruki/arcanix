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
    for s in ["#777777", "#ffffff", "#000000", "#abc", "#aaaaff00"] {
        let before = g.hex[1].clone();
        let _ = g.update(Msg::Hex(0, s.into()));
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
    let _ = g.update(Msg::Applied(0, true));
    assert!(!g.theme.glass());
}
