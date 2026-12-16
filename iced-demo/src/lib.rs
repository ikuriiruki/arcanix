pub mod glass;
pub mod i18n;
pub mod plugin_ui;
pub mod settings_store;
pub mod theme;
#[test]
fn i18n_number() {
    assert_eq!(
        i18n::Localiser::new("ru", &[], &i18n::PackSet::builtin()).n(999.96, 1),
        "1\u{a0}000,0"
    );
}
#[test]
fn builtin_theme_labels_translated() {
    let library = theme::Library::scan(&[]).0;
    for theme in ["arcanix", "arcanix-light"] {
        let loaded = library.load(theme);
        assert!(loaded.errors.is_empty());
        for field in loaded.file.fields() {
            for id in std::iter::once(&field.label_id).chain(
                field
                    .options
                    .iter()
                    .chain(&field.presets)
                    .map(|o| &o.label_id),
            ) {
                let id = id.as_ref().unwrap();
                for src in [include_str!("i18n/en.ftl"), include_str!("i18n/ru.ftl")] {
                    assert!(
                        src.lines()
                            .any(|line| line.split_once(" = ").is_some_and(|(key, _)| key == id)),
                        "{id}"
                    )
                }
            }
        }
    }
}
#[test]
fn pack_loads_and_falls_back() {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("de");
    std::fs::create_dir(&p).unwrap();
    std::fs::write(
        p.join("language.json"),
        r#"{"formatVersion":1,"tag":"de","name":"Deutsch"}"#,
    )
    .unwrap();
    std::fs::write(
        p.join("a.ftl"),
        "nav-foundations = Grundlagen\nnav-menu = { NUMBER($oops) }",
    )
    .unwrap();
    let packs = i18n::PackSet::scan(dir.path());
    let l = i18n::Localiser::new("de", &[], &packs);
    assert_eq!(l.t("nav-foundations", &[]), "Grundlagen");
    assert_eq!(l.t("nav-menu", &[]), "Radial menu");
}

#[test]
fn theme_strings_cannot_override_app() {
    let mut loaded = theme::Library::scan(&[]).0.load("arcanix");
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("en.ftl"),
        "nav-menu = Override\nfield-accent = Custom",
    )
    .unwrap();
    let patch:theme::ThemePatch=serde_json::from_str(r#"{"formatVersion":2,"id":"custom","name":"Custom","extends":"arcanix","strings":{"en":["en.ftl"]}}"#).unwrap();
    let mut budget = theme::Budget::capturing();
    loaded
        .apply_with_budget(&patch, dir.path(), &mut budget)
        .unwrap();
    assert!(budget.into_files().contains_key("en.ftl"));
    let l = i18n::Localiser::new("en", &[], &i18n::PackSet::builtin());
    let labels = l.with_theme(&loaded.assets);
    assert_eq!(labels.label(Some("field-accent"), "fallback"), "Custom");
    assert_eq!(labels.label(None, "field-accent"), "field-accent");
    assert_eq!(l.t("nav-menu", &[]), "Radial menu");
}
