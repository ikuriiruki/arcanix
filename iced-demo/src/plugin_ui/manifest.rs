use super::{Report, Severity, limits};
use crate::theme::{self, DiagKind};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
    time::Duration,
};
use toml::Spanned;

pub const SUPPORTED: (u16, u16) = (1, 0);
pub(super) const MANIFEST_FILE: &str = "plugin.toml"; // i18n-ignore: package file name

#[derive(Clone, Debug)]
pub struct Manifest {
    pub id: String,
    pub publisher: String,
    pub version: String,
    pub ui: UiSection,
    pub fields: Vec<FieldDecl>,
}

#[derive(Clone, Debug)]
pub struct UiSection {
    pub format: (u16, u16),
    pub popup: Option<String>,
    pub windows: BTreeMap<String, String>,
    pub settings: Option<String>,
    pub refresh: Option<Duration>,
}

impl UiSection {
    pub fn entries(&self) -> impl Iterator<Item = &String> {
        self.popup
            .iter()
            .chain(self.windows.values())
            .chain(self.settings.iter())
    }
}

#[derive(Clone, Debug)]
pub struct FieldDecl {
    pub key: String,
    pub kind: FieldKind,
    pub default: Option<Value>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldKind {
    Bool,
    Int,
    Float,
    Enum(Vec<String>),
    Text,
    Secret,
}

impl FieldKind {
    pub fn accepts(&self, value: &Value) -> bool {
        match self {
            Self::Bool => value.is_boolean(),
            Self::Int => value.is_i64(),
            Self::Float => value.as_f64().is_some_and(f64::is_finite),
            Self::Enum(choices) => value
                .as_str()
                .is_some_and(|s| choices.iter().any(|v| v == s)),
            Self::Text => value
                .as_str()
                .is_some_and(|s| s.len() <= limits::DATA_STRING),
            Self::Secret => false,
        }
    }
}

// Read the UI subset only. Other Shell manifest sections are not retained.
#[derive(Deserialize)]
struct Input {
    id: Spanned<String>,
    publisher: Spanned<String>,
    version: Spanned<String>,
    ui: Ui,
    #[serde(default)]
    fields: Vec<Spanned<Field>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ui {
    format: Spanned<String>,
    popup: Option<Spanned<String>>,
    #[serde(default)]
    windows: BTreeMap<String, Spanned<String>>,
    settings: Option<Spanned<String>>,
    refresh: Option<Spanned<String>>,
    variants: Option<Spanned<BTreeMap<String, BTreeMap<String, String>>>>,
}

#[derive(Deserialize)]
struct Field {
    key: Spanned<String>,
    #[serde(rename = "type")]
    kind: Spanned<Type>,
    options: Option<Spanned<Vec<String>>>,
    default: Option<Spanned<toml::Value>>,
}

#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Type {
    Bool,
    Int,
    Float,
    Enum,
    Text,
    Secret,
}

fn label(s: &str) -> bool {
    !s.trim().is_empty() && s.len() <= limits::DATA_STRING && !s.chars().any(char::is_control)
}

/// Stems are shared by all supported platforms. Forbid device names even on Linux.
pub(super) fn segment(s: &str) -> bool {
    if s.is_empty()
        || s.len() > 255
        || !s
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return false;
    }
    let lower = s.to_ascii_lowercase();
    // i18n-ignore: Windows device names
    !matches!(lower.as_str(), "con" | "aux" | "prn" | "nul")
        && !matches!(
            lower.as_bytes(),
            [b'c', b'o', b'm', b'0'..=b'9'] | [b'l', b'p', b't', b'0'..=b'9']
        )
}

impl Field {
    fn validate(self) -> Result<FieldDecl, (DiagKind, Range<usize>)> {
        let invalid = |span| (DiagKind::UiField, span);
        if !segment(self.key.get_ref()) {
            return Err(invalid(self.key.span()));
        }
        let kind_span = self.kind.span();
        let kind = self.kind.into_inner();
        if let Some(raw) = &self.default
            && matches!(kind, Type::Secret)
        {
            return Err((DiagKind::UiSecret, raw.span()));
        }
        if let Some(raw) = &self.options
            && !matches!(kind, Type::Enum)
        {
            return Err(invalid(raw.span()));
        }
        let kind = match kind {
            Type::Bool => FieldKind::Bool,
            Type::Int => FieldKind::Int,
            Type::Float => FieldKind::Float,
            Type::Text => FieldKind::Text,
            Type::Secret => FieldKind::Secret,
            Type::Enum => {
                let raw = self.options.ok_or_else(|| invalid(kind_span))?;
                let mut unique = BTreeSet::new();
                if raw.get_ref().is_empty()
                    || !raw.get_ref().iter().all(|v| label(v) && unique.insert(v))
                {
                    return Err(invalid(raw.span()));
                }
                FieldKind::Enum(raw.into_inner())
            }
        };
        let default = if let Some(raw) = self.default {
            let span = raw.span();
            let default = match raw.into_inner() {
                toml::Value::String(s) => Value::String(s),
                toml::Value::Integer(i) => i.into(),
                toml::Value::Float(f) if f.is_finite() => f.into(),
                toml::Value::Boolean(b) => b.into(),
                _ => return Err(invalid(span)),
            };
            if !kind.accepts(&default) {
                return Err(invalid(span));
            }
            Some(default)
        } else {
            None
        };
        Ok(FieldDecl {
            key: self.key.into_inner(),
            kind,
            default,
        })
    }
}

fn format_number(raw: &str) -> Option<(u16, u16)> {
    let (a, b) = raw.split_once('.')?;
    if ![a, b]
        .iter()
        .all(|part| part.bytes().all(|c| c.is_ascii_digit()))
    {
        return None;
    }
    Some((a.parse().ok()?, b.parse().ok()?))
}

fn duration(raw: &str) -> Option<Duration> {
    let (unit, digits) = raw.as_bytes().split_last()?;
    let scale = match unit {
        b's' => 1,
        b'm' => 60,
        b'h' => 3600,
        b'd' => 86400,
        _ => return None,
    };
    if !digits.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let n: u64 = std::str::from_utf8(digits).ok()?.parse().ok()?;
    Some(Duration::from_secs(n.checked_mul(scale)?))
}

pub(super) fn parse_manifest(source: &str, reports: &mut Vec<Report>) -> Result<Manifest, Report> {
    let file = MANIFEST_FILE;
    let err = |kind, span| Report::at(kind, file, source, span);
    let invalid = || Report::new(DiagKind::UiManifest, file);
    let input: Input = toml::from_str(source).map_err(|e: toml::de::Error| {
        e.span()
            .map_or_else(invalid, |s| err(DiagKind::UiManifest, s))
    })?;
    if !segment(input.id.get_ref()) {
        return Err(err(DiagKind::UiManifest, input.id.span()));
    }
    for raw in [&input.publisher, &input.version] {
        if !label(raw.get_ref()) {
            return Err(err(DiagKind::UiManifest, raw.span()));
        }
    }
    let ui = input.ui;
    let format = format_number(ui.format.get_ref())
        .ok_or_else(|| err(DiagKind::UiManifest, ui.format.span()))?;
    if format.0 != SUPPORTED.0 || format.1 > SUPPORTED.1 {
        return Err(err(DiagKind::UiFormatUnsupported, ui.format.span()));
    }
    let refresh = if let Some(raw) = ui.refresh {
        let d = duration(raw.get_ref()).ok_or_else(|| err(DiagKind::UiManifest, raw.span()))?;
        if d.as_secs() < 30 {
            return Err(err(DiagKind::UiRefreshTooShort, raw.span()));
        }
        Some(d)
    } else {
        None
    };
    if let Some(variants) = ui.variants {
        let mut warning = err(DiagKind::UiVariants, variants.span());
        warning.severity = Severity::Warning;
        reports.push(warning);
    }
    for (name, path) in &ui.windows {
        if !segment(name) {
            return Err(err(DiagKind::UiManifest, path.span()));
        }
    }
    let mut paths = BTreeSet::new();
    for path in ui
        .popup
        .iter()
        .chain(ui.windows.values())
        .chain(ui.settings.iter())
    {
        let s = path.get_ref();
        // i18n-ignore: entry point layout
        let stem = s.strip_prefix("ui/").and_then(|v| v.strip_suffix(".xml"));
        if !theme::relative(s) || !stem.is_some_and(segment) {
            return Err(err(DiagKind::FileEscape, path.span()));
        }
        if !paths.insert(s) {
            return Err(err(DiagKind::UiManifest, path.span()));
        }
    }
    let mut fields = Vec::new();
    let mut keys = BTreeSet::new();
    for raw in input.fields {
        let span = raw.get_ref().key.span();
        let field = raw
            .into_inner()
            .validate()
            .map_err(|(kind, span)| err(kind, span))?;
        if !keys.insert(field.key.clone()) {
            return Err(err(DiagKind::UiField, span));
        }
        fields.push(field);
    }
    Ok(Manifest {
        id: input.id.into_inner(),
        publisher: input.publisher.into_inner(),
        version: input.version.into_inner(),
        fields,
        ui: UiSection {
            format,
            refresh,
            popup: ui.popup.map(Spanned::into_inner),
            settings: ui.settings.map(Spanned::into_inner),
            windows: ui
                .windows
                .into_iter()
                .map(|(k, v)| (k, v.into_inner()))
                .collect(),
        },
    })
}
