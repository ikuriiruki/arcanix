use serde_json::{Value, json};
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::{TempDir, tempdir};

fn cli() -> Command {
    Command::new(env!("CARGO_BIN_EXE_arcanix-check"))
}

fn run(root: impl AsRef<Path>, args: &[&str], exit: i32) -> String {
    let Output {
        status,
        stdout,
        stderr,
    } = cli().arg(root.as_ref()).args(args).output().unwrap();
    let text = String::from_utf8(stdout).unwrap();
    assert!(stderr.is_empty(), "{}", String::from_utf8_lossy(&stderr));
    assert_eq!(status.code(), Some(exit), "{text}");
    text
}

fn reports(root: &Path, exit: i32) -> Vec<Value> {
    serde_json::from_str(&run(root, &["--json", "--lang", "en"], exit)).unwrap()
}

fn write(root: &Path, file: &str, content: &str) {
    let path = root.join(file);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn package(body: &str, extra: &str) -> TempDir {
    let dir = tempdir().unwrap();
    let root = dir.path();
    let manifest = include_str!("../plugins/broken/unknown-element/plugin.toml");
    write(root, "plugin.toml", &format!("{manifest}\n{extra}\n"));
    write(root, "languages/en/main.ftl", "title = Hello");
    write(
        root,
        "ui/popup.xml",
        &format!(r#"<window format="1" kind="popup">{body}</window>"#),
    );
    dir
}

fn fixture(root: &Path, name: &str, mut input: Value) {
    input["clock"] = json!("2026-12-13T12:00:00Z");
    write(root, &format!("preview/{name}.json"), &input.to_string());
}

#[test]
fn check_reference_clean() {
    let root = Path::new("plugins/agent-limits");
    assert_eq!(run(root, &[], 0), "");
    assert!(reports(root, 0).is_empty());
}

#[test]
fn check_broken_json() {
    let mut cases = 0;
    for entry in fs::read_dir("plugins/broken").unwrap() {
        let path = entry.unwrap().path();
        if !path.is_dir() {
            continue;
        }
        let code = fs::read_to_string(path.join("expected.txt")).unwrap();
        let data = reports(&path, 1);
        assert!(
            data.iter().any(|r| r["code"] == code.trim()
                && r["severity"] == "error"
                && r["line"].as_u64().unwrap() >= 1
                && r["col"].as_u64().unwrap() >= 1
                && r["path"].is_array()
                && r["message"].is_string()),
            "{path:?}: {data:?}"
        );
        cases += 1;
    }
    assert!(cases >= 14);
}

#[test]
fn check_did_you_mean() {
    let dir = package(r#"<text if="false" expr-text="dta.x"/>"#, "");
    let root = dir.path();
    let data = reports(root, 1);
    assert_eq!(data[0]["code"], "ui-expr-root");
    assert_eq!(data[0]["suggestion"], "data");
    let en = run(root, &["--lang", "en"], 1);
    assert!(en.starts_with("error ui-expr-root ui/popup.xml:1:"), "{en}");
    assert!(
        en.ends_with("[popup] Unknown name in this scope (did you mean data?)\n"),
        "{en}"
    );
    let ru = run(root, &["--lang", "ru"], 1);
    assert!(ru.contains("Неизвестное имя в этой области видимости") && ru.contains("data"));
    assert!(!ru.contains("did you mean"));
}

#[test]
fn emit_schema_matches_committed() {
    let dir = tempdir().unwrap();
    let out = dir.path().join("schema");
    for _ in 0..2 {
        let result = cli().arg("--emit-schema").arg(&out).output().unwrap();
        assert!(result.status.success() && result.stdout.is_empty() && result.stderr.is_empty());
    }
    assert_eq!(fs::read_dir(&out).unwrap().count(), 5);
    for file in [
        "arcanix-ui-1.xsd",
        "llms.txt",
        "reference.md",
        "manifest.schema.json",
        "fixture.schema.json",
    ] {
        let committed = fs::read_to_string(Path::new("plugins/schema").join(file)).unwrap();
        assert_eq!(
            fs::read_to_string(out.join(file)).unwrap(),
            committed.replace("\r\n", "\n")
        );
    }
}

#[test]
fn nested_fixture_observation_preserves_unicode_range_and_warning() {
    let dir = package(
        "<outer/>",
        r#"variants = { surface = { card = "raised" } }"#,
    );
    let root = dir.path();
    write(
        root,
        "ui/components/outer.xml",
        r#"<component format="1" name="outer"><inner/></component>"#,
    );
    let file = "ui/components/inner.xml";
    let line = r#"  <!-- 灯💡 --> <text expr-text="data.missing"/>"#;
    write(
        root,
        file,
        &format!("<component format=\"1\" name=\"inner\">\r\n{line}\r\n</component>"),
    );
    fixture(root, "error", json!({"error":true}));
    fixture(root, "empty", json!({"data":{}}));
    fixture(root, "valid", json!({"data":{"missing":"ok"}}));
    let col = line.split_once("data").unwrap().0.chars().count() + 1;
    let data = reports(root, 0);
    assert_eq!(data.len(), 2, "{data:?}");
    assert_eq!(data[0]["severity"], "warning");
    assert_eq!(data[0]["code"], "ui-variants");
    assert_eq!(
        data[1],
        json!({
            "code":"ui-expr-undefined", "severity":"observation", "file":file,
            "line":2, "col":col, "end_line":2, "end_col":col + "data.missing".len(),
            "path":["popup","outer","inner"], "message":"Missing value in expression",
            "suggestion":null
        })
    );
    assert_eq!(data, reports(root, 0));
}

#[test]
fn renders_every_window_and_fixture_and_keeps_fatal_errors() {
    let dir = package(
        r#"<text expr-text="data.name"/>"#,
        r#"windows = { second = "ui/second.xml" }"#,
    );
    let root = dir.path();
    write(
        root,
        "ui/second.xml",
        r#"<window format="1" kind="window"><list><divider for="a in data.rows" key="a"/></list></window>"#,
    );
    fixture(root, "first", json!({"data":{"rows":["a"]}}));
    fixture(
        root,
        "last",
        json!({"stale":true,"data":{"name":"ok","rows":["b","b"]}}),
    );
    let data = reports(root, 1);
    assert_eq!(data.len(), 2, "{data:?}");
    assert_eq!(data[0]["severity"], "observation");
    assert_eq!(data[0]["path"], json!(["popup"]));
    assert_eq!(data[1]["severity"], "error");
    assert_eq!(data[1]["path"], json!(["second"]));
    assert_eq!(data[1]["code"], "ui-key");
}

#[test]
fn invalid_properties_structure_and_budget_are_not_observations() {
    let rows: Vec<_> = (0..1000).map(|i| json!({"id":i.to_string()})).collect();
    for (body, code) in [
        (
            r#"<progress expr-amount="data.amount"/>"#,
            "ui-attribute-type",
        ),
        (
            r#"<list><divider for="a in data.amount" key="a"/></list>"#,
            "ui-for-syntax",
        ),
        (
            r#"<list><column for="r in data.rows" key="r.id"><text for="s in data.rows | sort('id')" key="s.id" expr-text="s.id"/></column></list>"#,
            "ui-budget",
        ),
    ] {
        let dir = package(body, "");
        fixture(
            dir.path(),
            "sample",
            json!({"data":{"amount":101,"rows":rows}}),
        );
        let data = reports(dir.path(), 1);
        assert_eq!(data[0]["code"], code);
        assert_eq!(data[0]["severity"], "error");
    }
}

#[test]
fn secret_marker_never_leaves_loader() {
    let dir = package(
        "<divider/>",
        "[[fields]]\nkey = \"token\"\ntype = \"secret\"",
    );
    fixture(
        dir.path(),
        "invalid",
        json!({"settings":{"token":"LEAK_MARKER"}}),
    );
    for args in [&["--lang", "en"][..], &["--lang", "ru", "--json"][..]] {
        let output = run(dir.path(), args, 1);
        assert!(output.contains("ui-secret"));
        assert!(!output.contains("LEAK_MARKER"));
        if args.contains(&"--json") {
            let data: Vec<Value> = serde_json::from_str(&output).unwrap();
            assert_eq!(
                data[0]["message"],
                "Секретные значения запрещены в интерфейсе плагина"
            );
        }
    }
}

#[test]
fn undefined_constant_or_key_is_fatal() {
    for body in [
        r#"<text expr-text="['ok'][2]"/>"#,
        r#"<list><divider for="a in data.rows" key="a.id"/></list>"#,
    ] {
        let dir = package(body, "");
        fixture(dir.path(), "sample", json!({"data":{"rows":[{}]}}));
        let data = reports(dir.path(), 1);
        assert_eq!(data[0]["severity"], "error");
        assert_eq!(data[0]["code"], "ui-expr-undefined");
    }
}

#[test]
fn cli_rejects_malformed_invocations() {
    for args in [
        &[][..],
        &["--emit-schema"],
        &["plugins/agent-limits", "--unknown"],
        &["plugins/agent-limits", "--lang", "xx"],
        &["plugins/agent-limits", "--lang"],
        &["plugins/agent-limits", "--emit-schema", "schema"],
    ] {
        let out = cli().args(args).output().unwrap();
        assert!(!out.status.success());
        assert!(out.stdout.is_empty());
        assert!(String::from_utf8_lossy(&out.stderr).contains("arcanix-check"));
    }
}

#[test]
fn unused_or_handled_fixture_reads_do_not_hide_undefined() {
    for expr in [
        "data.name ~ ['ok'][2]",
        "data.missing if false else ['ok'][2]",
        "(data.missing | default('')) ~ ['ok'][2]",
    ] {
        let dir = package(&format!(r#"<text expr-text="{expr}"/>"#), "");
        fixture(dir.path(), "sample", json!({"data":{"name":"Alice"}}));
        let out = reports(dir.path(), 1);
        assert_eq!(out[0]["severity"], "error", "{expr}");
        assert_eq!(out[0]["code"], "ui-expr-undefined", "{expr}");
    }
}

#[test]
fn shared_fluent_argument_span_keeps_strict_error_in_either_fixture_order() {
    for static_arg_name in ["first", "last"] {
        let dyn_arg_name = if static_arg_name == "first" {
            "last"
        } else {
            "first"
        };
        let args = json!({ (dyn_arg_name): "data.name", (static_arg_name): "[1][2]" });
        let args = args.to_string();
        let dir = package(
            &format!(r#"<text text-id="title" text-args='{args}'/>"#),
            "",
        );
        let root = dir.path();
        write(
            root,
            "languages/en/main.ftl",
            "title = { $first } / { $last }",
        );
        let xml = fs::read_to_string(root.join("ui/popup.xml")).unwrap();
        let col = xml.find(&args).unwrap() + 1;
        fixture(root, "sample", json!({"data":{}}));
        let data = reports(root, if static_arg_name == "first" { 1 } else { 0 });
        assert_eq!(data.len(), 1, "{data:?}");
        assert_eq!(data[0]["col"], col);
        assert_eq!(data[0]["end_col"], col + args.len());
        assert_eq!(data[0]["code"], "ui-expr-undefined");
        assert_eq!(
            data[0]["severity"],
            if static_arg_name == "first" {
                "error"
            } else {
                "observation"
            }
        );
        if static_arg_name == "first" {
            continue;
        }
        // The first argument can fail as an observation or succeed and reach
        // the second (strict) argument. Both share the XML attribute range.
        for (missing, present) in [("a", "z"), ("z", "a")] {
            fixture(root, missing, json!({"data":{}}));
            fixture(root, present, json!({"data":{"name":"Alice"}}));
            let out = reports(root, 1);
            assert_eq!(out.len(), 1, "{out:?}");
            assert_eq!(out[0]["severity"], "error");
            assert_eq!(out[0]["code"], "ui-expr-undefined");
            assert_eq!(out[0]["col"], col);
        }
    }
}

#[test]
fn provenance_follows_actual_component_argument_and_sorted_loop_row() {
    for (argument, expected) in [
        ("row", "observation"),
        ("{}", "error"),
        ("({} if data.flag else row)", "error"),
    ] {
        let dir = package(
            &format!(
                r#"<column><inner for="row in data.rows | sort('id')" key="row.id" prop-obj="{argument}"/></column>"#
            ),
            "",
        );
        let root = dir.path();
        write(
            root,
            "ui/components/inner.xml",
            r#"<component format="1" name="inner" props="obj:object"><text expr-text="props.obj.missing"/></component>"#,
        );
        fixture(
            root,
            "sample",
            json!({"data":{"flag":true,"rows":[{"id":"a"}]}}),
        );
        let out = reports(root, i32::from(expected == "error"));
        assert_eq!(out.len(), 1, "{out:?}");
        assert_eq!(out[0]["severity"], expected);
        assert_eq!(out[0]["path"], json!(["popup", "inner"]));
        assert_eq!(out[0]["code"], "ui-expr-undefined");
    }
}
#[test]
fn check_uses_real_builtin_themes_and_does_not_hide_later_failures() {
    // Fixture tokens are proposed style variants, not the semantic theme
    // consumed by templates. A clean theme read must not cut off rendering.
    for mode in ["dark", "light"] {
        let control =
            format!(r#"<progress if="theme.mode == '{mode}'" expr-amount="data.amount"/>"#);
        let dir = package(
            &format!(
                r#"<column>
            <text expr-text="theme.mode"/>
            <text expr-text="theme.accent"/>
            <text expr-text="theme.levels.ok"/>
            {control}
        </column>"#
            ),
            "",
        );
        fixture(
            dir.path(),
            "sample",
            json!({
                "data":{"amount":101},
                "tokens":{"mode":"plugin-override","accent":null,"levels":{}}
            }),
        );
        let output = reports(dir.path(), 1);
        assert_eq!(output.len(), 1, "{output:?}");
        assert_eq!(output[0]["code"], "ui-attribute-type");
        assert_eq!(output[0]["severity"], "error");
        assert_eq!(output[0]["line"], 5);
    }
}

#[test]
fn missing_theme_path_is_a_fatal_error_not_a_fixture_observation() {
    let dir = package(r#"<text expr-text="theme.levels.missing"/>"#, "");
    fixture(
        dir.path(),
        "variant",
        json!({"data":{}, "tokens":{"levels":{"missing":"do not use"}}}),
    );
    fixture(dir.path(), "sample", json!({"data":{}}));
    let output = reports(dir.path(), 1);
    assert_eq!(output.len(), 1);
    assert_eq!(output[0]["code"], "ui-expr-undefined");
    assert_eq!(output[0]["severity"], "error");
}
