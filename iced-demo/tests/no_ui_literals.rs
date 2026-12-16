// Only technical literals in their declaring source file are exempt.
fn technical(path: &str, s: &str) -> bool {
    let allowed: &[&str] = match path {
        "src/bin/arcanix-gallery/appearance.rs" => &[
            "#RRGGBB",
            "accent",
            "body",
            "caption",
            "darkening",
            "en",
            "font.weights",
            "hex{i}",
            "language-{tag}",
            "lang{i}-{irow}",
            "level.critical",
            "material",
            "mica",
            "motion.speed",
            "reset{i}",
            "roundness",
            "ru",
            "strong",
            "system",
            "title",
            "value",
            "visibility.acrylic",
            "visibility.mica",
            "{i}{key}",
            "{i}{k}",
            "{i}{}",
        ],
        "src/bin/arcanix-gallery/controls.rs" => &[
            "body",
            "caption",
            "card",
            "check",
            "critical",
            "display",
            "font.{role}.size",
            "font.{role}.weight",
            "level",
            "level.critical",
            "level.neutral",
            "level.ok",
            "level.warn",
            "list{i}",
            "neutral",
            "ok",
            "sample-input",
            "size.bar",
            "strong",
            "text.primary",
            "text.secondary",
            "time",
            "title",
            "toggle",
            "value",
            "warn",
            "{index}{on}",
        ],
        "src/bin/arcanix-gallery/debug.rs" => &[
            "CPU · tiny-skia",
            "GPU · wgpu",
            "WGPU_BACKEND",
            "body",
            "caption",
            "card",
            "cpu",
            "display",
            "font.weights",
            "gpu",
            "material",
            "mean",
            "motion.speed",
            "n",
            "stress",
            "system",
            "title",
            "value",
            "worst",
        ],
        "src/bin/arcanix-gallery/editor.rs" => &[
            "#{r:02X}{g:02X}{b:02X}",
            "A",
            "B",
            "G",
            "R",
            "accent",
            "body",
            "boolean",
            "caption",
            "card",
            "channel-{k}-{i}",
            "color",
            "dark",
            "edit-{k}",
            "editor-{a:?}",
            "enum",
            "example",
            "example.base",
            "example.layer",
            "extends",
            "field-{k}",
            "field-{}",
            "first",
            "font.",
            "formatVersion",
            "group{g:?}",
            "id",
            "integer",
            "key",
            "level.critical",
            "light",
            "menu.",
            "mode",
            "motion.",
            "my-theme",
            "name",
            "number",
            "parents",
            "pick-{k}",
            "pick-{}",
            "preset-{}-{}",
            "preview",
            "strong",
            "text.primary",
            "theme.json",
            "title",
            "value",
            "window",
            "window.solid",
            "{a:02X}",
            "{k}-base",
            "{k}-fit",
            "{k}-image",
            "{k}-layer-{i}",
            "{k}-solid",
            "{k}-{i}",
            "{v} · {}",
        ],
        "src/bin/arcanix-gallery/examples.rs" => &[
            "Arcanix",
            "accent",
            "body",
            "caption",
            "darkening",
            "ex-apply",
            "ex-dim",
            "ex-material",
            "ex-reset",
            "example",
            "level.critical",
            "material",
            "strong",
            "text.secondary",
            "title",
        ],
        "src/bin/arcanix-gallery/limits_panel.rs" => &[
            " · Free",
            " · Plus",
            " · Pro",
            "A",
            "Antigravity",
            "C",
            "Claude",
            "Codex",
            "Copilot",
            "body",
            "card",
            "ex-sort",
            "example.logo0.bg",
            "example.logo0.fg",
            "example.logo1.bg",
            "example.logo1.fg",
            "example.logo2.bg",
            "example.logo2.fg",
            "example.logo3.bg",
            "example.logo3.fg",
            "font.caption.size",
            "level.critical",
            "level.neutral",
            "level.ok",
            "size.bar",
            "space.card",
            "strong",
            "text.secondary",
            "time",
            "title",
        ],
        "src/bin/arcanix-gallery/focus.rs" => &[
            "body",
            "duplicate focus ids",
            "missing {start}",
            "no traversal",
        ],
        "src/bin/arcanix-gallery/main.rs" => &[
            "--diagnose-theme",
            "--small",
            "--theme",
            "WGPU_BACKEND",
            "WGPU_DX12_PRESENTATION_SYSTEM",
            "accent",
            "acrylic",
            "arcanix",
            "body",
            "caption",
            "display",
            "dx12",
            "en",
            "exit",
            "languages",
            "level.critical",
            "material",
            "mica",
            "min",
            "nav{i}",
            "section{}",
            "sidebar",
            "solid",
            "space.pad",
            "strong",
            "system",
            "target/gallery-{i}-{}x{}.rgba",
            "text.primary",
            "text.secondary",
            "theme-diagnostics",
            "themes",
            "window",
            "{name} {} {:?}",
        ],
        "src/bin/arcanix-gallery/menu.rs" => &[
            "BT",
            "VPN",
            "Wi-Fi",
            "accent",
            "base",
            "caption",
            "exit",
            "font.{role}.size",
            "line",
            "menu.arc",
            "menu.corner",
            "menu.gap",
            "menu.hover",
            "menu.hub",
            "menu.inner",
            "menu.link",
            "menu.link_deep",
            "menu.pop",
            "menu.pressed",
            "menu.radius",
            "menu.ring",
            "menu.ring_gap",
            "menu.sector",
            "menu.selected",
            "motion.scale",
            "motion.shift",
            "size.icon_menu",
            "strong",
            "text.primary",
            "text.secondary",
        ],
        "src/bin/arcanix-gallery/motion.rs" => &[
            "base",
            "body",
            "caption",
            "card",
            "exit",
            "fast",
            "key",
            "motion.shift",
            "popup",
            "strong",
            "text.primary",
            "value",
        ],
        "src/glass.rs" => &["gpu", "system"],
        "src/i18n/mod.rs" => &[
            "ago",
            "days",
            "display",
            "duration",
            "en",
            "en-XA",
            "file",
            "hours",
            "id",
            "minutes",
            "n",
            "until",
            "value",
            "{prefix}-short",
            "{prefix}-{unit}",
        ],
        "src/i18n/packs.rs" => &[
            ".ftl",
            "aux",
            "con",
            "en",
            "en-XA",
            "en.ftl",
            "file",
            "folder",
            "id",
            "language.json",
            "languages",
            "nul",
            "prn",
            "ru",
            "ru.ftl",
            "system",
            "tag",
            "theme",
            "{id}.ftl",
            "{} ({t})",
        ],
        "src/main.rs" => &[
            "../settings.json",
            "ORBIT",
            "ORBIT_NO_MSAA",
            "ORBIT_RENDER_LOG",
            "gpu",
            "iced_wgpu",
            "renderer",
            "settings.json",
            "tiny-skia",
            "wgpu",
        ],
        "src/settings_store.rs" => &[
            ".config",
            "APPDATA",
            "ARCANIX_CONFIG_DIR",
            "Arcanix",
            "HOME",
            "XDG_CONFIG_HOME",
            "arcanix",
            "config",
            "language",
            "settings.json",
            "system",
        ],
        "src/theme/catalog.rs" => &[
            "../../assets/fonts/MedeoSans-Light.ttf",
            "../../assets/fonts/MedeoSans-Medium.ttf",
            "../../assets/fonts/MedeoSans-Regular.ttf",
            "../../assets/fonts/MedeoSans-SemiBold.ttf",
            "../../assets/lucide/activity.svg",
            "../../assets/lucide/app-window.svg",
            "../../assets/lucide/calendar.svg",
            "../../assets/lucide/check.svg",
            "../../assets/lucide/chevron-right.svg",
            "../../assets/lucide/circle-dot.svg",
            "../../assets/lucide/cloud.svg",
            "../../assets/lucide/folder.svg",
            "../../assets/lucide/minus.svg",
            "../../assets/lucide/music.svg",
            "../../assets/lucide/palette.svg",
            "../../assets/lucide/play.svg",
            "../../assets/lucide/power.svg",
            "../../assets/lucide/refresh-cw.svg",
            "../../assets/lucide/search.svg",
            "../../assets/lucide/sliders-horizontal.svg",
            "../../assets/lucide/timer.svg",
            "../../assets/lucide/toggle-left.svg",
            "../../assets/lucide/triangle-alert.svg",
            "../../assets/lucide/x.svg",
            "accent",
            "caption",
            "card",
            "controls.ghost",
            "controls.pressed",
            "controls.segment_track",
            "controls.track",
            "font.{role}.size",
            "font.{role}.weight",
            "glow",
            "glow.blur",
            "glow.hover",
            "glow.hover_blur",
            "interaction.dark",
            "interaction.disabled",
            "interaction.light",
            "line",
            "radius.button",
            "radius.control",
            "radius.window",
            "selection",
            "selection.pressed",
            "stroke-width=\"2\"",
            "stroke-width=\"{stroke}\"",
            "strong",
            "surface.card",
            "surface.control",
            "surface.control-hover",
            "surface.row-hover",
            "text.primary",
            "text.secondary",
            "value",
            "window.shadow",
            "window.shadow_blur",
            "window.shadow_y",
            "window.solid",
        ],
        "src/theme/files.rs" => &["/proc/self/fd/{}", "parents", "rel", "system"],
        "src/theme/fonts.rs" => &["body", "caption", "display", "k", "strong", "title"],
        "src/theme/library.rs" => &[
            "arcanix",
            "arcanix-light",
            "card",
            "example",
            "first",
            "font.family",
            "icon.stroke",
            "id",
            "k",
            "light.json",
            "path",
            "second",
            "theme.json",
            "themes",
            "window",
            "{k} {v}",
        ],
        "src/theme/mod.rs" => &[
            "#BDB1FF",
            "#ffffff",
            ".curve",
            ".ms",
            "Medeo Sans",
            "accent",
            "acrylic",
            "alpha",
            "boolean",
            "builtin schema",
            "card",
            "color",
            "controls.knob",
            "controls.toggle_height",
            "controls.toggle_width",
            "dark",
            "darkening",
            "default",
            "default.json",
            "diagnostic",
            "duplicate token {key}",
            "enum",
            "example",
            "fields",
            "first",
            "font.body.size",
            "font.family",
            "font.strong.size",
            "font.title.size",
            "icon.stroke",
            "id",
            "integer",
            "interaction.dark",
            "interaction.disabled",
            "interaction.light",
            "interaction.press_scale",
            "k",
            "level.critical",
            "light",
            "material",
            "menu.corner",
            "menu.gap",
            "menu.inner",
            "menu.radius",
            "menu.ring",
            "mica",
            "mode",
            "motion.scale",
            "motion.speed",
            "number",
            "ref",
            "s",
            "setting",
            "solid",
            "text.primary",
            "tokens",
            "unique theme tokens",
            "validated theme",
            "visibility",
            "visibility.acrylic",
            "visibility.mica",
            "window",
            "window.solid",
            "window.veil",
        ],
        "src/theme/motion.rs" => &[
            "--default",
            "--file",
            "--group",
            "--key",
            "-j",
            "AnimationDurationFactor",
            "KDE",
            "Motion setting unavailable",
            "XDG_CURRENT_DESKTOP",
            "animations:enabled",
            "cubic-bezier(",
            "ease",
            "ease-in",
            "ease-in-out",
            "ease-out",
            "emphasized",
            "enable-animations",
            "get",
            "getoption",
            "gnome",
            "gsettings",
            "hyprctl",
            "hyprland",
            "int",
            "kde",
            "kdeglobals",
            "kreadconfig6",
            "linear",
            "motion.speed",
            "motion.{kind}.curve",
            "motion.{k}.ms",
            "org.gnome.desktop.interface",
            "system",
        ],
        "src/theme/patch.rs" => &[
            "arcanix",
            "arcanix-light",
            "aux",
            "con",
            "first",
            "id",
            "images/",
            "k",
            "nul",
            "owner",
            "path",
            "prn",
            "second",
            "setting",
        ],
        "src/theme/svg_check.rs" => &[
            "<!DOCTYPE",
            "<!ENTITY",
            "d x y x1 y1 x2 y2 cx cy r rx ry width height viewBox fill stroke stroke-width stroke-linecap stroke-linejoin stroke-opacity fill-opacity opacity transform points offset stop-color stop-opacity id class clip-path mask gradientUnits gradientTransform",
            "first",
            "href",
            "http://www.w3.org/1999/xlink",
            "http://www.w3.org/2000/svg",
            "svg",
            "svg g path circle ellipse line polyline polygon rect defs title desc linearGradient radialGradient stop clipPath mask",
            "url",
            "url(",
            "{i:?}",
        ],
        "src/theme/widget.rs" => &[
            "accent",
            "base",
            "body",
            "card",
            "controls.check",
            "controls.check_radius",
            "controls.handle",
            "controls.knob",
            "controls.off",
            "controls.segment_height",
            "controls.segment_track",
            "controls.slider_track",
            "controls.swatch",
            "controls.toggle_height",
            "controls.toggle_width",
            "fast",
            "interaction.focus",
            "interaction.focus_gap",
            "interaction.press_scale",
            "radius.button",
            "radius.control",
            "size.button",
            "size.handle",
            "size.track",
            "stroke-width=\"2\"",
            "stroke-width=\"3\"",
            "surface.control",
            "text.primary",
            "text.secondary",
            "wheel",
            "{id}-{index}",
        ],
        _ => &[],
    };
    allowed.contains(&s)
}
#[test]
fn scanner_self_test() {
    assert_eq!(scan(r#"fn view(){text("close");}"#), ["close"]);
    let bad = scan(r##"fn view(){row![text("Hello"),column![r#"Привет"#,format!("Time {n}")]];}"##);
    assert_eq!(bad.len(), 3);
    assert_eq!(scan(r#"fn view(){text("\u{48}ello");}"#), ["Hello"]);
    assert!(scan(r#"fn view(){text("nav-menu"); /* greeting */}"#).is_empty());
    assert!(scan("fn view(){\n// i18n-ignore: fixture\ntext(\"Fixture\");\n}").is_empty());
}
use syn::{
    buffer::{Cursor, TokenBuffer},
    visit::Visit,
};
const EN: &str = include_str!("../src/i18n/en.ftl");
fn known(s: &str) -> bool {
    EN.lines()
        .any(|l| l.split_once(" = ").is_some_and(|(k, _)| k == s))
}
#[derive(Default)]
struct Scan(Vec<String>);
impl Scan {
    fn literal(&mut self, s: String) {
        if s.chars().any(char::is_alphabetic) && !known(&s) {
            self.0.push(s)
        }
    }
    fn tokens(&mut self, mut c: Cursor<'_>) {
        while !c.eof() {
            if let Some((inner, _, _, next)) = c.any_group() {
                self.tokens(inner);
                c = next
            } else if let Some((lit, next)) = c.literal() {
                if let Ok(s) = syn::parse_str::<syn::LitStr>(&lit.to_string()) {
                    self.literal(s.value())
                }
                c = next
            } else {
                c = c.token_tree().unwrap().1
            }
        }
    }
}
impl<'a> Visit<'a> for Scan {
    fn visit_attribute(&mut self, _: &syn::Attribute) {}
    fn visit_item_mod(&mut self, m: &syn::ItemMod) {
        if m.ident != "tests"
            && !m.attrs.iter().any(|a| {
                a.path().is_ident("cfg") && a.parse_args::<syn::Ident>().is_ok_and(|i| i == "test")
            })
        {
            syn::visit::visit_item_mod(self, m)
        }
    }
    fn visit_item_fn(&mut self, f: &syn::ItemFn) {
        if !f.attrs.iter().any(|a| a.path().is_ident("test")) {
            syn::visit::visit_item_fn(self, f)
        }
    }
    fn visit_lit_str(&mut self, l: &syn::LitStr) {
        self.literal(l.value())
    }
    fn visit_macro(&mut self, m: &syn::Macro) {
        self.tokens(TokenBuffer::new2(m.tokens.clone()).begin())
    }
}
fn scan(s: &str) -> Vec<String> {
    let mut v = Scan::default();
    v.visit_file(&syn::parse_file(s).unwrap());
    let mut previous = false;
    for line in s.lines() {
        let marker = line
            .split_once("// i18n-ignore:")
            .filter(|(_, r)| !r.trim().is_empty());
        if previous || marker.is_some() {
            let code = marker.map_or(line, |(code, _)| code);
            for item in v.0.clone() {
                if code.contains(&format!("{item:?}"))
                    && let Some(i) = v.0.iter().position(|v| v == &item)
                {
                    v.0.remove(i);
                }
            }
        }
        previous = marker.is_some_and(|(code, _)| code.trim().is_empty());
    }
    v.0
}
#[test]
fn dynamic_ids_exist() {
    for tag in ["ru", "en"] {
        assert!(known(&format!("language-{tag}")))
    }
    for prefix in ["duration", "ago", "until"] {
        for unit in ["days", "hours", "minutes", "short"] {
            assert!(known(&format!("{prefix}-{unit}")))
        }
    }
}
#[test]
fn no_ui_literals() {
    let mut pending = vec![std::path::PathBuf::from("src")];
    let mut failures = std::collections::BTreeSet::new();
    while let Some(path) = pending.pop() {
        if path.is_dir() {
            pending.extend(std::fs::read_dir(path).unwrap().flatten().map(|e| e.path()));
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs")
            || matches!(
                path.file_name().unwrap().to_str(),
                Some("orbit-glass.rs" | "tests.rs")
            )
        {
            continue;
        }
        let src = std::fs::read_to_string(&path).unwrap();
        for s in scan(&src) {
            let file = path.to_string_lossy().replace('\\', "/");
            if !technical(&file, &s) {
                failures.insert((file, s));
            }
        }
    }
    for s in &failures {
        println!("{s:?}");
    }
    assert!(failures.is_empty());
}
