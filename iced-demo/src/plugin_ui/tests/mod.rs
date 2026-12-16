use super::*;
use crate::theme::DiagKind;
use serde_json::json;
use std::{fs, path::Path, sync::Arc, time::Duration};

#[cfg(test)]
mod sample {
    use super::*;
    pub const MANIFEST: &str = include_str!("../../../plugins/agent-limits/plugin.toml");

    pub fn write(dir: &Path, path: &str, data: impl AsRef<[u8]>) {
        let path = dir.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, data).unwrap();
    }

    pub fn package(text: &str) -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        write(d.path(), "plugin.toml", text);
        write(d.path(), "ui/popup.xml", "<window/>");
        write(d.path(), "languages/en/main.ftl", "title = Hello");
        d
    }

    pub fn errors(path: &Path) -> Vec<Report> {
        read_package(path).err().unwrap()
    }

    pub fn kind(path: &Path) -> DiagKind {
        errors(path)[0].diag.kind
    }

    pub fn fixture(path: &Path, mut input: serde_json::Value) {
        if input.get("clock").is_none() {
            input["clock"] = json!("2026-12-13T12:00:00Z");
        }
        write(path, "preview/test.json", input.to_string());
    }

    pub fn svg(side: u32) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{side}" height="{side}"><rect width="1" height="1"/></svg>"#
        )
    }

    pub fn public(settings: &Settings) -> serde_json::Value {
        serde_json::Value::Object(
            settings
                .iter_public()
                .map(|(key, value)| (key.to_owned(), value.clone()))
                .collect(),
        )
    }

    pub fn png(w: u32, h: u32) -> Vec<u8> {
        let mut bytes = std::io::Cursor::new(Vec::new());
        image::RgbaImage::new(w, h)
            .write_to(&mut bytes, image::ImageFormat::Png)
            .unwrap();
        bytes.into_inner()
    }
}
use sample::*;

#[test]
fn reads_reference_package() {
    let pkg = read_package(Path::new("plugins/agent-limits")).unwrap();
    let m = &pkg.manifest;
    assert_eq!(m.id, "agent-limits");
    assert_eq!(m.publisher, "arcanix");
    assert_eq!(m.ui.format, SUPPORTED);
    assert_eq!(m.ui.popup.as_deref(), Some("ui/popup.xml"));
    assert_eq!(m.ui.refresh, Some(Duration::from_secs(300)));
    assert_eq!(m.fields.len(), 2);
    assert_eq!(m.fields[1].key, "token");
    assert_eq!(m.fields[1].kind, FieldKind::Secret);
    assert!(pkg.files.contains_key("ui/components/limit.xml"));
    assert!(pkg.files.contains_key("languages/en/main.ftl"));
    assert!(pkg.reports.is_empty());
    assert_eq!(pkg.fixtures.len(), 5);
    assert!(matches!(pkg.fixtures["empty"].snapshot, Snapshot::Ready(_)));
    assert!(matches!(pkg.fixtures["stale"].snapshot, Snapshot::Stale(_)));
    assert!(matches!(pkg.fixtures["error"].snapshot, Snapshot::Error));
    let f = &pkg.fixtures["default"];
    assert_eq!(f.settings.get("display"), Some(&json!("remaining")));
    assert!(!f.settings.has("token"));
    assert!(f.actions.accepts("load-details", &[json!("claude")]));
    assert!(!f.actions.accepts("load-details", &[json!(4)]));
    assert!(!f.actions.accepts("unknown", &[]));
    assert!(pkg.images.by_id("claude").is_some());
    assert!(pkg.images.by_id("icons/claude.svg").is_none());
    assert!(pkg.images.by_path("icons/claude.svg").is_some());
}

#[test]
fn refresh_minimum() {
    let dir = package(&MANIFEST.replace("5m", "10s"));
    assert_eq!(kind(dir.path()).id(), "error-ui-refresh-too-short");
}

#[test]
fn newer_minor_rejected() {
    assert_eq!(
        kind(Path::new("plugins/broken/newer-minor")).id(),
        "error-ui-format-unsupported"
    );
}

#[test]
fn escape_rejected() {
    for s in [
        "../x.xml",
        "ui/components/x.xml",
        "ui/../x.xml",
        "ui/CON.xml",
        "ui/x\\u005cy.xml",
    ] {
        let d = package(&MANIFEST.replace("ui/popup.xml", s));
        assert_eq!(kind(d.path()), DiagKind::FileEscape);
    }
}

#[test]
fn package_budget_shared() {
    let d = package(MANIFEST);
    for i in 0..8 {
        write(
            d.path(),
            &format!("ui/components/item-{i}.xml"),
            vec![b' '; 256 << 10],
        );
    }
    assert_eq!(kind(d.path()), DiagKind::UiLimit);
}

#[test]
fn component_name_one_segment() {
    let d = package(MANIFEST);
    write(d.path(), "ui/components/a/b.xml", "<component/>");
    assert_eq!(kind(d.path()), DiagKind::FileEscape);
}

#[test]
fn variants_warn_without_discarding_accepted_sources() {
    let d = package(&MANIFEST.replace(
        "refresh =",
        "variants = { surface = { card = \"raised\" } }\nrefresh =",
    ));
    let pkg = read_package(d.path()).unwrap();
    assert_eq!(pkg.reports.len(), 1);
    let r = &pkg.reports[0];
    assert_eq!(r.severity, Severity::Warning);
    assert_eq!(r.location.line, 8);
    assert_eq!(r.file, "plugin.toml");
    assert!(r.range.is_some());
}

#[test]
fn unicode_byte_offsets_become_one_based_character_columns() {
    let text = "a\n我🏠x\n";
    let r = Report::at(DiagKind::UiManifest, "plugin.toml", text, 5..10);
    assert_eq!(
        r.location,
        Location {
            line: 2,
            col: 2,
            end_line: 2,
            end_col: 4
        }
    );
    assert_eq!(
        Report::new(DiagKind::UiManifest, "f").location,
        Location {
            line: 1,
            col: 1,
            end_line: 1,
            end_col: 1
        }
    );
}

#[test]
fn secrets_never_reach_reports_or_success_values() {
    let d = package(&format!("{MANIFEST}\ndefault = \"private-marker\""));
    let e = errors(d.path());
    assert_eq!(e[0].diag.kind, DiagKind::UiSecret);
    assert!(!format!("{e:?}").contains("private-marker"));
    let d = package(MANIFEST);
    for val in [json!("private-marker"), json!(null), json!(false)] {
        fixture(d.path(), json!({"settings":{"token":val}}));
        let e = errors(d.path());
        assert_eq!(e[0].diag.kind, DiagKind::UiSecret);
        assert!(!format!("{e:?}").contains("private-marker"));
    }
    write(
        d.path(),
        "preview/test.json",
        r#"{"settings":{"token":"private-marker"}"#,
    );
    let e = errors(d.path());
    assert!(!format!("{e:?}").contains("private-marker"));
    assert_eq!(e[0].file, "preview/test.json");
    assert!(e[0].range.is_some());
    fixture(d.path(), json!({"secret_presence":{"token":true}}));
    let p = read_package(d.path()).unwrap();
    let f = &p.fixtures["test"];
    assert!(matches!(f.snapshot, Snapshot::Loading));
    assert!(f.settings.has("token"));
    assert_eq!(public(&f.settings), json!({"display":"remaining"}));
}

#[test]
fn invalid_declarations_and_fixtures() {
    for t in [
        MANIFEST.replace("remaining\", \"used", "used\", \"used"),
        MANIFEST.replace("default = \"remaining\"", "default = \"other\""),
        MANIFEST.replace("token", "display"),
        MANIFEST.replace("secret", "unknown"),
        MANIFEST.replace("5m", "18446744073709551615h"),
        MANIFEST.replace("1.0\"", "1.0.0\""),
    ] {
        assert!(read_package(package(&t).path()).is_err());
    }
    let d = package(MANIFEST);
    for f in [
        json!({"settings":{"display":"extra"}}),
        json!({"settings":{"display":false}}),
        json!({"settings":{"missing":42}}),
        json!({"settings":null}),
        json!({"secret_presence":{"display":true}}),
        json!({"secret_presence":{"token":"yes"}}),
        json!({"data":{}, "error":true}),
        json!({"stale":true}),
        json!({"error":"yes"}),
        json!({"clock":"2026-02-29T00:00:00Z"}),
        json!({"clock":"2024-02-29T25:00:00Z"}),
        json!({"clock":"2026-12-13T12:00:00+02:00"}),
        json!({"clock":"2026-12-13T12:00:00Zx"}),
        json!({"clock":"未未未未未未未"}),
        json!({"tokens":[]}),
        json!({"locale":"/"}),
        json!({"actions":[{"id":"a","args":[]},{"id":"a","args":[]}]}),
        json!({"actions":[{"id":"a","args":["bad"]}]}),
    ] {
        fixture(d.path(), f.clone());
        assert!(read_package(d.path()).is_err(), "{f}");
    }
    fixture(d.path(), json!({"clock":"2024-02-29T00:00:00.123Z"}));
    assert_eq!(
        read_package(d.path()).unwrap().fixtures["test"]
            .clock
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap(),
        Duration::new(1_709_164_800, 123_000_000)
    );
}

#[test]
fn data_limits_include_keys_depth_and_serialized_size() {
    let mut nested = json!(null);
    for _ in 0..17 {
        nested = json!([nested]);
    }
    let many_keys =
        serde_json::Value::Object((0..20_001).map(|i| (i.to_string(), json!(0))).collect());
    for v in [
        nested,
        many_keys,
        json!(vec![0; 1001]),
        json!({"a".repeat(4097):true}),
        json!("x".repeat(4097)),
        json!(vec!["\n".repeat(4096); 65]),
    ] {
        assert_eq!(check_data(&v).unwrap_err().diag.kind, DiagKind::UiLimit);
    }
    check_data(&json!(vec![0; 1000])).unwrap();
    let d = package(MANIFEST);
    fixture(d.path(), json!({"data":vec![0;1001]}));
    assert_eq!(kind(d.path()), DiagKind::UiLimit);
}

#[test]
fn individual_and_aggregate_limits() {
    let d = package(MANIFEST);
    write(d.path(), "ui/popup.xml", vec![0; (256 << 10) + 1]);
    assert_eq!(kind(d.path()), DiagKind::UiLimit);
    let d = package(MANIFEST);
    for i in 0..64 {
        write(d.path(), &format!("ui/x-{i}.xml"), "");
    }
    assert_eq!(kind(d.path()), DiagKind::UiLimit);
    let d = package(MANIFEST);
    for i in 0..64 {
        write(d.path(), &format!("languages/aa-{i:03}/main.ftl"), "");
    }
    assert_eq!(kind(d.path()), DiagKind::UiLimit);
    let d = package(MANIFEST);
    for i in 0..1025 {
        write(d.path(), &format!("ui/{i}.ignore"), "");
    }
    assert_eq!(kind(d.path()), DiagKind::UiLimit);
}

#[test]
fn mixed_files_share_a_single_package_budget() {
    let d = package(MANIFEST);
    for i in 0..31 {
        write(
            d.path(),
            &format!("languages/en/{i}.ftl"),
            vec![b' '; 256 << 10],
        );
    }
    write(d.path(), "ui/extra.xml", vec![b' '; 255 << 10]);
    write(
        d.path(),
        "preview/demo.json",
        format!(
            r#"{{"clock":"2026-12-13T00:00:00Z","data":"{}"}}"#,
            "x".repeat(2048)
        ),
    );
    assert_eq!(kind(d.path()), DiagKind::UiLimit);
}

#[cfg(unix)]
#[test]
fn linked_directories_rejected() {
    for path in ["ui/components", "preview", "icons", "languages/ru"] {
        let d = package(MANIFEST);
        let other = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(other.path(), d.path().join(path)).unwrap();
        assert_eq!(kind(d.path()), DiagKind::FileLink);
    }
}

#[test]
fn bounded_assets_reject_bad_svg_dimensions_and_ambiguous_ids() {
    let d = package(MANIFEST);
    for bytes in [
        b"not xml".to_vec(),
        br#"<svg xmlns="http://www.w3.org/2000/svg" width="1" height="1"><script/></svg>"#.to_vec(),
        svg(4097).into_bytes(),
        svg(0).into_bytes(),
        br#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 NaN 1"/>"#.to_vec(),
    ] {
        write(d.path(), "icons/item.svg", bytes);
        assert!(read_package(d.path()).is_err());
    }
    let d = package(MANIFEST);
    write(d.path(), "icons/item.png", png(4097, 1));
    assert!(read_package(d.path()).is_err());
    let d = package(MANIFEST);
    write(d.path(), "icons/item.svg", svg(16));
    write(d.path(), "icons/item.png", png(1, 1));
    assert!(read_package(d.path()).is_err());
    let d = package(MANIFEST);
    write(d.path(), "icons/a.svg", svg(2001));
    write(d.path(), "icons/b.svg", svg(2001));
    assert_eq!(kind(d.path()), DiagKind::UiLimit);
}

#[test]
fn lazy_pixels_come_from_original_bytes_and_are_shared() {
    let d = package(MANIFEST);
    write(d.path(), "icons/item.png", png(2, 1));
    let p = read_package(d.path()).unwrap();
    let asset = p.images.by_id("item").unwrap();
    assert_eq!(asset.size(), (2, 1));
    assert!(!asset.is_materialized());
    write(d.path(), "icons/item.png", "changed");
    let a = asset.materialize().unwrap();
    let b = p
        .images
        .by_path("icons/item.png")
        .unwrap()
        .materialize()
        .unwrap();
    assert!(Arc::ptr_eq(&a, &b));
    assert!(matches!(a.as_ref(), ImageData::Rgba(rgba) if rgba.len() == 8));
    assert!(p.images.by_path("../icons/item.png").is_none());
    assert!(p.images.by_id("absent").is_none());
}

#[test]
fn named_windows_and_public_fields_are_typed() {
    let extra = r#"
[[fields]]
key = "enabled"
type = "bool"
default = true

[[fields]]
key = "count"
type = "int"
default = 3

[[fields]]
key = "ratio"
type = "float"
default = 0.25

[[fields]]
key = "name"
type = "text"
default = "ok"
"#;
    let manifest = MANIFEST.replace(
        "refresh = \"5m\"",
        "windows = { main = \"ui/main.xml\" }\nsettings = \"ui/settings.xml\"\nrefresh = \"30s\"",
    ) + extra;
    let d = package(&manifest);
    assert_eq!(kind(d.path()), DiagKind::FileRead);
    write(d.path(), "ui/main.xml", "<window/>");
    write(d.path(), "ui/settings.xml", "<window/>");
    fixture(d.path(), json!({"settings":{"count":5}}));
    let p = read_package(d.path()).unwrap();
    assert_eq!(p.manifest.ui.windows["main"], "ui/main.xml");
    assert_eq!(p.manifest.ui.settings.as_deref(), Some("ui/settings.xml"));
    assert_eq!(p.manifest.ui.refresh, Some(Duration::from_secs(30)));
    assert_eq!(
        public(&p.fixtures["test"].settings),
        json!({
            "display":"remaining", "enabled":true, "count":5, "ratio":0.25, "name":"ok"
        })
    );
    fixture(d.path(), json!({"settings":{"count":0.5}}));
    assert_eq!(kind(d.path()), DiagKind::UiSettings);
}

#[test]
fn literal_images_cannot_be_requested_by_data_id() {
    let d = package(MANIFEST);
    write(d.path(), "images/avatar.png", png(2, 2));
    write(d.path(), "icons/avatar.svg", svg(16));
    let p = read_package(d.path()).unwrap();
    assert_eq!(p.images.by_id("avatar").unwrap().size(), (16, 16));
    assert_eq!(
        p.images.by_path("images/avatar.png").unwrap().size(),
        (2, 2)
    );
    assert!(p.images.by_id("images/avatar.png").is_none());
    assert!(p.images.by_path("images/../icons/avatar.svg").is_none());
    assert!(matches!(
        p.images
            .by_id("avatar")
            .unwrap()
            .materialize()
            .unwrap()
            .as_ref(),
        ImageData::Svg(_)
    ));
}

#[test]
fn every_broken_xml_example_reaches_the_next_stage() {
    for entry in fs::read_dir("plugins/broken").unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() && !path.ends_with("newer-minor") {
            assert!(read_package(&path).is_ok(), "{}", path.display());
        }
    }
}

#[test]
fn fixture_defaults_are_shared_instead_of_copied_per_file() {
    let mut manifest = MANIFEST.to_string();
    for i in 0..48 {
        manifest += &format!(
            "\n[[fields]]\nkey = \"setting-{i}\"\ntype = \"text\"\ndefault = \"{}\"\n",
            "x".repeat(3072)
        );
    }
    let d = package(&manifest);
    for i in 0..64 {
        write(
            d.path(),
            &format!("preview/plain-{i}.json"),
            r#"{"clock":"2026-12-13T00:00:00Z"}"#,
        );
    }
    fixture(d.path(), json!({"settings":{"display":"used"}}));
    let p = read_package(d.path()).unwrap();
    let default = p.fixtures["plain-0"].settings.get("setting-0").unwrap();
    assert_eq!(default.as_str().unwrap().len(), 3072);
    for f in p.fixtures.values() {
        assert!(std::ptr::eq(default, f.settings.get("setting-0").unwrap()));
    }
    assert_eq!(
        p.fixtures["test"].settings.get("display"),
        Some(&json!("used"))
    );
}

#[test]
fn semantic_reports_point_to_the_offending_manifest_or_fixture_field() {
    let bad_id = MANIFEST.replace("id = \"agent-limits\"", "\n\nid = \"bad/id\"");
    assert_eq!(errors(package(&bad_id).path())[0].location.line, 3);

    let bad_window = MANIFEST.replace(
        "refresh = \"5m\"",
        "windows = { \"bad/key\" = \"ui/one.xml\" }",
    );
    assert_eq!(errors(package(&bad_window).path())[0].location.line, 8);

    let d = package(MANIFEST);
    let cases = [
        (
            r#"{
 "settings": {
   "token":"private-marker"
 },
 "clock":"2026-12-13T00:00:00Z"
}"#,
            3,
            DiagKind::UiSecret,
        ),
        (
            r#"{
 "clock":"2026-12-13T00:00:00Z",
 "settings": {
   "display":false
 }
}"#,
            4,
            DiagKind::UiSettings,
        ),
        (
            r#"{
 "settings":{},
 "clock":"2026-02-29T00:00:00Z"
}"#,
            3,
            DiagKind::UiClock,
        ),
        (
            r#"{
 "clock":"2026-12-13T00:00:00Z",
 "locale":"bad/locale"
}"#,
            3,
            DiagKind::UiFixture,
        ),
        (
            r#"{
 "clock":"2026-12-13T00:00:00Z",
 "actions":[{
   "id":"a/invalid",
   "args":[]
 }]
}"#,
            4,
            DiagKind::UiFixture,
        ),
        (
            r#"{
 "clock":"2026-12-13T00:00:00Z",
 "stale":true
}"#,
            3,
            DiagKind::UiFixture,
        ),
    ];
    for (source, line, kind) in cases {
        write(d.path(), "preview/test.json", source);
        let reports = errors(d.path());
        let r = &reports[0];
        assert_eq!(r.diag.kind, kind);
        assert_eq!(r.location.line, line);
        assert!(r.range.is_some());
        assert!(!format!("{reports:?}").contains("private-marker"));
    }
}

#[cfg(windows)]
#[test]
fn junction_directories_rejected() {
    for path in ["ui/components", "preview", "icons", "languages/ru"] {
        let d = package(MANIFEST);
        let other = tempfile::tempdir().unwrap();
        // cmd treats "/components" as a switch, so join segment by segment.
        let link = path
            .split('/')
            .fold(d.path().to_path_buf(), |p, s| p.join(s));
        assert!(
            std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .arg(link)
                .arg(other.path())
                .status()
                .unwrap()
                .success()
        );
        assert_eq!(kind(d.path()), DiagKind::FileLink);
    }
}

#[cfg(test)]
mod xml_registry;

mod compiler;
mod expr;
mod handler;
mod render;
mod state;
