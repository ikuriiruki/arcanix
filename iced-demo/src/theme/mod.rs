mod diag;
pub use diag::*;
mod catalog;
pub use catalog::*;
use iced::Color;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashSet},
    sync::{Arc, OnceLock},
};
pub const DEFAULT_JSON: &str = include_str!("default.json");
pub type ThemeSettings = BTreeMap<String, Value>;
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThemeFile {
    #[serde(default)]
    pub backgrounds: BTreeMap<String, Background>,
    #[serde(default)]
    pub extends: Option<String>,
    format_version: u32,
    id: String,
    name: String,
    settings_version: u32,
    fields: Vec<Field>,
    #[serde(deserialize_with = "unique_tokens")]
    pub tokens: ThemeSettings,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct Field {
    pub key: String,
    #[serde(default, rename = "labelId", skip_serializing_if = "Option::is_none")]
    pub label_id: Option<String>,
    pub label: String,
    #[serde(rename = "type")]
    kind: String,
    pub default: Value,
    pub portable: bool,
    min: Option<f64>,
    max: Option<f64>,
    step: Option<f64>,
    #[serde(default)]
    pub options: Vec<OptionDef>,
    #[serde(default)]
    pub presets: Vec<OptionDef>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct OptionDef {
    #[serde(default, rename = "labelId", skip_serializing_if = "Option::is_none")]
    pub label_id: Option<String>,
    pub label: String,
    pub value: String,
    #[serde(default)]
    #[serde(deserialize_with = "unique_tokens")]
    pub tokens: ThemeSettings,
}
impl Field {
    fn valid(&self, v: &Value) -> bool {
        match self.kind.as_str() {
            "color" => v.as_str().is_some_and(|s| s.len() == 7 && hex(s).is_some()),
            "enum" => self.options.iter().any(|o| v == &o.value),
            "boolean" => v.is_boolean(),
            "integer" | "number" => v.as_f64().is_some_and(|x| {
                let (Some(lo), Some(hi)) = (self.min, self.max) else {
                    return false;
                };
                let step = self.step.unwrap_or(1.);
                let q = (x - lo) / step;
                step > 0.
                    && x >= lo
                    && x <= hi
                    && (self.kind != "integer" || x.fract() == 0.)
                    && (q - q.round()).abs() < 1e-5
            }),
            _ => false,
        }
    }
}
pub fn hex(s: &str) -> Option<Color> {
    let s = s.strip_prefix('#')?;
    if !s.is_ascii() || !matches!(s.len(), 6 | 8) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    let [r, g, b, a] = if s.len() == 6 {
        (n << 8 | 255).to_be_bytes()
    } else {
        n.to_be_bytes()
    };
    Some(Color::from_rgba8(r, g, b, a as f32 / 255.))
}
#[derive(Debug, Clone)]
pub struct Tokens {
    colors: BTreeMap<String, Color>,
    values: ThemeSettings,
}
fn color(
    k: &str,
    raw: &ThemeSettings,
    stack: &mut HashSet<String>,
    out: &mut BTreeMap<String, Color>,
) -> Result<Color, Diagnostic> {
    if let Some(c) = out.get(k) {
        return Ok(*c);
    }
    if !stack.insert(k.into()) {
        return Err(Diagnostic::new(DiagKind::TokenCycle).arg("k", &k));
    }
    let v = raw
        .get(k)
        .ok_or_else(|| Diagnostic::new(DiagKind::MissingReference).arg("k", &k))?;
    let c = if let Some(s) = v.as_str() {
        hex(s).ok_or_else(|| Diagnostic::new(DiagKind::InvalidColor).arg("k", &k))?
    } else {
        let r = v["ref"]
            .as_str()
            .ok_or_else(|| Diagnostic::new(DiagKind::InvalidReference).arg("k", &k))?;
        let a = v["alpha"]
            .as_f64()
            .filter(|a| (0.0..=1.).contains(a))
            .ok_or_else(|| Diagnostic::new(DiagKind::InvalidOpacity).arg("k", &k))?;
        if v.as_object().map(|o| o.len()) != Some(2) {
            return Err(Diagnostic::new(DiagKind::InvalidValue).arg("k", &k));
        }
        Color {
            a: a as f32,
            ..color(r, raw, stack, out)?
        }
    };
    stack.remove(k);
    out.insert(k.into(), c);
    Ok(c)
}
pub fn base() -> &'static ThemeFile {
    static FILE: OnceLock<ThemeFile> = OnceLock::new();
    FILE.get_or_init(|| {
        count(0);
        serde_json::from_str(DEFAULT_JSON).expect("builtin schema")
    })
}
fn validate(k: &str, v: &Value) -> bool {
    let Some(base) = self::base().tokens.get(k) else {
        return false;
    };
    match k {
        "accent" => return v.as_str().is_some_and(|s| s.len() == 7 && hex(s).is_some()),
        "motion.speed" | "darkening" | "visibility.acrylic" | "visibility.mica" => {
            return self::base()
                .fields
                .iter()
                .find(|f| f.key == k)
                .unwrap()
                .valid(v);
        }
        "interaction.press_scale"
        | "motion.scale"
        | "interaction.disabled"
        | "interaction.light"
        | "interaction.dark" => {
            return v.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n));
        }
        _ => {}
    }
    if base.is_number() {
        return v.as_f64().is_some_and(|n| {
            (0. ..=10000.).contains(&n)
                && (n > 0. || k.starts_with("visibility") || k == "darkening" || k.ends_with(".ms"))
        });
    }
    if k == "mode" {
        return matches!(v.as_str(), Some("dark" | "light"));
    }
    if k == "material" {
        return matches!(v.as_str(), Some("solid" | "mica" | "acrylic"));
    }
    if k == "font.family" {
        return v
            .as_str()
            .is_some_and(|s| !s.trim().is_empty() && s.len() <= 64);
    }
    if k.ends_with(".curve") {
        return v.as_str().and_then(Curve::parse).is_some();
    }
    v.as_str().and_then(hex).is_some()
}
fn resolve(
    f: &ThemeFile,
    settings: &ThemeSettings,
    bundles: bool,
) -> Result<(Tokens, ThemeSettings), Diagnostic> {
    let mut raw = f.tokens.clone();
    let mut values = ThemeSettings::new();
    for field in &f.fields {
        let v = settings
            .get(&field.key)
            .filter(|v| field.valid(v))
            .unwrap_or(&field.default);
        values.insert(field.key.clone(), v.clone());
        if bundles && let Some(o) = field.options.iter().find(|o| v == &o.value) {
            raw.extend(o.tokens.clone())
        }
    }
    for (k, v) in &mut raw {
        if let Some(s) = v["setting"].as_str() {
            if v.as_object().unwrap().len() != 1 || s != k {
                return Err(Diagnostic::new(DiagKind::InvalidSetting).arg("k", &k));
            }
            *v = values
                .get(s)
                .ok_or_else(|| Diagnostic::new(DiagKind::UnknownSetting).arg("s", &s))?
                .clone()
        }
    }
    let mut colors = BTreeMap::new();
    for (k, v) in &raw {
        if v.is_object() || v.as_str().and_then(hex).is_some() {
            let c = color(k, &raw, &mut HashSet::new(), &mut colors)?;
            if !validate(k, &Value::String("#ffffff".into())) || k == "accent" && c.a != 1. {
                return Err(Diagnostic::new(DiagKind::CheckValue).arg("k", &k));
            }
        } else if !validate(k, v) {
            return Err(Diagnostic::new(DiagKind::TokenType).arg("k", &k));
        }
    }
    let n = |k: &str| raw[k].as_f64().unwrap();
    if n("menu.inner") <= 7.
        || n("menu.inner") + 2. * n("menu.corner") >= n("menu.radius")
        || n("menu.gap") >= 45.
        || n("menu.ring") <= 2. * n("menu.corner")
        || n("controls.knob") > n("controls.toggle_height")
        || n("controls.toggle_height") > n("controls.toggle_width")
    {
        return Err(Diagnostic::new(DiagKind::ControlSize));
    }
    Ok((
        Tokens {
            colors,
            values: raw,
        },
        values,
    ))
}
// Reject duplicates before serde_json::Value can overwrite a previous token.
fn unique_tokens<'de, D: serde::Deserializer<'de>>(d: D) -> Result<ThemeSettings, D::Error> {
    struct Map;
    impl<'de> serde::de::Visitor<'de> for Map {
        type Value = ThemeSettings;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("unique theme tokens")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut entries: A,
        ) -> Result<ThemeSettings, A::Error> {
            let mut out = ThemeSettings::new();
            while let Some((key, value)) = entries.next_entry::<String, Value>()? {
                if out.contains_key(&key) {
                    return Err(serde::de::Error::custom(format!("duplicate token {key}")));
                }
                out.insert(key, value);
            }
            Ok(out)
        }
    }
    d.deserialize_map(Map)
}
pub fn parse(json: &str) -> Result<ThemeFile, Diagnostic> {
    let f: ThemeFile =
        serde_json::from_str(json).map_err(|e| Diagnostic::new(DiagKind::ThemeHeader).detail(e))?;
    check(f)
}
pub fn check(f: ThemeFile) -> Result<ThemeFile, Diagnostic> {
    if f.extends.is_some()
        || f.format_version != 2
        || f.settings_version == 0
        || f.id.is_empty()
        || f.name.is_empty()
    {
        return Err(Diagnostic::new(DiagKind::ThemeHeader));
    }
    for (k, b) in &f.backgrounds {
        if !matches!(k.as_str(), "window" | "card" | "example") {
            return Err(Diagnostic::new(DiagKind::CheckValue).arg("k", &k));
        }
        b.validate()?;
    }
    for k in self::base().tokens.keys() {
        if !f.tokens.contains_key(k) {
            return Err(Diagnostic::new(DiagKind::MissingToken).arg("k", &k));
        }
    }
    if f.tokens.len() != self::base().tokens.len() {
        return Err(Diagnostic::new(DiagKind::ExtraToken));
    }
    let mut keys = HashSet::new();
    let mut owners = BTreeMap::new();
    for field in &f.fields {
        if let Some(expected) = self::base().fields.iter().find(|e| e.key == field.key)
            && (field.kind != expected.kind
                || field.min != expected.min
                || field.max != expected.max
                || field.step != expected.step)
        {
            return Err(Diagnostic::new(DiagKind::FieldBounds).arg("first", &field.key));
        }
        if field.options.len() > 64
            || field.presets.len() > 64
            || (field.kind != "enum" && !field.options.is_empty())
            || (field.kind != "color" && !field.presets.is_empty())
        {
            return Err(Diagnostic::new(DiagKind::FieldOptions).arg("first", &field.key));
        }
        if field.key == "material"
            && field
                .options
                .iter()
                .any(|o| !validate("material", &Value::String(o.value.clone())))
        {
            return Err(Diagnostic::new(DiagKind::UnknownMaterial));
        }
        if !keys.insert(&field.key) || !field.valid(&field.default) {
            return Err(Diagnostic::new(DiagKind::FieldValue).arg("first", &field.key));
        }
        let mut options = HashSet::new();
        for o in field.options.iter().chain(&field.presets) {
            if !options.insert(&o.value) || !field.valid(&Value::String(o.value.clone())) {
                return Err(Diagnostic::new(DiagKind::OptionValue).arg("first", &o.value));
            }
            for (k, v) in &o.tokens {
                if !validate(k, v)
                    || owners
                        .insert(k, &field.key)
                        .is_some_and(|old| old != &field.key)
                {
                    return Err(Diagnostic::new(DiagKind::InvalidOverride).arg("k", &k));
                }
            }
        }
    }
    for field in &self::base().fields {
        if !keys.contains(&field.key) {
            return Err(Diagnostic::new(DiagKind::MissingField).arg("first", &field.key));
        }
    }
    resolve(&f, &ThemeSettings::new(), false)?;
    resolve(&f, &ThemeSettings::new(), true)?;
    Ok(f)
}
#[derive(Clone, Debug)]
pub struct ArcanixTheme {
    family: &'static str,
    pub assets: Arc<Assets>,
    file: Arc<ThemeFile>,
    tokens: Arc<Tokens>,
    icons: Arc<Vec<iced::widget::svg::Handle>>,
    settings: Arc<ThemeSettings>,
    dwm: bool,
    revision: u64,
    name: String,
}
impl Default for ArcanixTheme {
    fn default() -> Self {
        static T: OnceLock<ArcanixTheme> = OnceLock::new();
        T.get_or_init(|| Self::from_file(self::base().clone(), ThemeSettings::new()).unwrap())
            .clone()
    }
}
impl ArcanixTheme {
    pub fn tokens(&self) -> &Tokens {
        &self.tokens
    }
    pub fn file(&self) -> &ThemeFile {
        &self.file
    }
    pub fn from_file(file: ThemeFile, s: ThemeSettings) -> Result<Self, Diagnostic> {
        let (t, settings) = resolve(&file, &s, true)?;
        Ok(Self {
            family: lookup(t.values["font.family"].as_str().unwrap_or_default())
                .unwrap_or("Medeo Sans"),
            name: file.id.clone(),
            assets: Default::default(),
            file: Arc::new(file),
            settings: Arc::new(settings),
            icons: icons(t.values["icon.stroke"].as_f64().unwrap() as f32, &[]),
            tokens: Arc::new(t),
            dwm: false,
            revision: 0,
        })
    }
    pub fn reset_settings(&mut self) {
        let dwm = self.dwm;
        *self = Self::with_assets(
            (*self.file).clone(),
            self.assets.clone(),
            Default::default(),
        )
        .expect("validated theme");
        self.dwm = dwm;
    }
    pub fn set(&mut self, k: &str, v: Value) -> Result<(), Diagnostic> {
        if !self.settings.contains_key(k) {
            return Err(Diagnostic::new(DiagKind::InvalidValue).arg("k", &k));
        }
        let mut s = (*self.settings).clone();
        s.insert(k.into(), v);
        let (t, s) = resolve(&self.file, &s, true)?;
        let stroke = t.values["icon.stroke"].as_f64().unwrap() as f32;
        if stroke != self.n("icon.stroke") {
            self.icons = icons(stroke, &self.assets.overrides);
        }
        self.tokens = Arc::new(t);
        self.settings = Arc::new(s);
        self.bump();
        Ok(())
    }
    fn bump(&mut self) {
        self.revision += 1;
        self.name = format!("{}#{}", self.file.id, self.revision)
    }
    pub fn set_dwm_ok(&mut self, d: bool) {
        self.dwm = d;
        self.bump()
    }
    pub fn glass(&self) -> bool {
        self.dwm && self.value("material") != "solid"
    }
    pub fn field(&self, k: &str) -> &Field {
        self.file.fields.iter().find(|x| x.key == k).unwrap()
    }
    pub fn value(&self, k: &str) -> &Value {
        &self.settings[k]
    }
    pub fn n(&self, k: &str) -> f32 {
        self.tokens.values[k].as_f64().unwrap() as f32
    }
    pub fn c(&self, k: &str) -> Color {
        self.tokens.colors[k]
    }
    pub fn colors(&self) -> impl Iterator<Item = (&str, Color)> {
        self.tokens.colors.iter().map(|(k, c)| (k.as_str(), *c))
    }
    pub fn backdrop(&self) -> Color {
        let d = 1. - self.n("darkening") / 100.;
        if self.glass() {
            let key = if self.value("material") == "mica" {
                "visibility.mica"
            } else {
                "visibility.acrylic"
            };
            Color {
                a: 1. - self.n(key) / 100. * d,
                ..self.c("window.veil")
            }
        } else {
            let c = self.c("window.solid");
            Color::from_rgb(c.r * d, c.g * d, c.b * d)
        }
    }
    pub fn dialog_theme(&self) -> Self {
        let b = self.c("window.solid");
        if b.a < 1.
            || ["level.critical", "text.primary"].iter().any(|k| {
                let c = self.c(k);
                c.a < 1. || contrast(c, b) < 4.5
            })
            || self.n("font.title.size") < 17.
            || self.n("font.body.size") < 14.
            || self.n("font.strong.size") < 14.
        {
            Self::default()
        } else {
            self.clone()
        }
    }
}
pub fn contrast(a: Color, b: Color) -> f32 {
    let l = |c: Color| {
        let [r, g, b, _] = c.into_linear();
        0.2126 * r + 0.7152 * g + 0.0722 * b + 0.05
    };
    l(a).max(l(b)) / l(a).min(l(b))
}
pub fn on_accent(a: Color) -> Color {
    let best = |x, y| {
        if contrast(a, x) > contrast(a, y) {
            x
        } else {
            y
        }
    };
    let c = best(
        Color::from_rgb8(13, 17, 24),
        Color::from_rgb8(238, 241, 247),
    );
    if contrast(a, c) >= 4.5 {
        c
    } else {
        best(Color::BLACK, Color::WHITE)
    }
}
mod motion;
#[cfg(test)]
mod tests;
pub use motion::*;
pub mod gallery;
pub mod widget;

#[cfg(feature = "theme-diagnostics")]
static COUNTS: [std::sync::atomic::AtomicUsize; 4] =
    [const { std::sync::atomic::AtomicUsize::new(0) }; 4];
fn count(_index: usize) {
    #[cfg(feature = "theme-diagnostics")]
    COUNTS[_index].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}
#[cfg(feature = "theme-diagnostics")]
pub fn diagnostics() -> [usize; 4] {
    std::array::from_fn(|i| COUNTS[i].load(std::sync::atomic::Ordering::Relaxed))
}
#[cfg(feature = "theme-diagnostics")]
pub fn diagnostic_theme() -> ArcanixTheme {
    count(3);
    let mut raw: Value = serde_json::from_str(DEFAULT_JSON).unwrap();
    raw["id"] = Value::from("diagnostic");
    raw["fields"][0]["default"] = Value::from("#BDB1FF");
    raw["tokens"]["level.critical"] = Value::from("#252632");
    ArcanixTheme::from_file(parse(&raw.to_string()).unwrap(), ThemeSettings::new()).unwrap()
}

mod layer;
pub use layer::layer;
mod patch;
pub use patch::*;
mod files;
pub use files::*;
mod library;
pub use library::*;
mod plugin;
pub(crate) use plugin::builtin_plugin_values;
impl ArcanixTheme {
    pub fn light(&self) -> bool {
        self.tokens.values["mode"] == "light"
    }
}
pub fn over(t: Color, b: Color) -> Color {
    let a = t.a + b.a * (1. - t.a);
    if a == 0. {
        return Color::TRANSPARENT;
    }
    let f = |x: f32, y: f32| (x * t.a + y * b.a * (1. - t.a)) / a;
    Color::from_rgba(f(t.r, b.r), f(t.g, b.g), f(t.b, b.b), a)
}
mod fonts;
pub use fonts::*;
mod svg_check;
pub use svg_check::*;
