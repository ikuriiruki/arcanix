use super::*;

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FieldPatch {
    pub key: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "labelId")]
    pub label_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presets: Option<Vec<OptionDef>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options: Option<BTreeMap<String, OptionPatch>>,
}
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OptionPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(rename = "labelId")]
    pub label_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tokens: Option<ThemeSettings>,
}
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ThemePatch {
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub strings: BTreeMap<String, Vec<String>>,
    pub format_version: u32,
    pub id: String,
    pub name: String,
    pub extends: String,
    #[serde(default, deserialize_with = "unique_tokens")]
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub tokens: ThemeSettings,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldPatch>,
    #[serde(default)]
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub define: Vec<Field>,
    #[serde(default)]
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub fonts: BTreeMap<String, String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub icons: BTreeMap<String, String>,
    #[serde(default)]
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub backgrounds: BTreeMap<String, Background>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(tag = "type", rename_all = "lowercase", deny_unknown_fields)]
pub enum Background {
    Solid {
        color: String,
    },
    Washes {
        base: String,
        layers: Vec<(f32, String)>,
    },
    Image {
        path: String,
        fit: Fit,
    },
}
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    Cover,
    Contain,
} // → iced::ContentFit::Cover / Contain

pub const BUILTIN: [&str; 2] = ["arcanix", "arcanix-light"];
pub fn valid_id(id: &str) -> Result<(), Diagnostic> {
    if !(1..=48).contains(&id.len())
        || !id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        || BUILTIN.contains(&id)
        || matches!(id, "con" | "prn" | "aux" | "nul")
        || matches!(
            id.as_bytes(),
            [b'c', b'o', b'm', b'1'..=b'9'] | [b'l', b'p', b't', b'1'..=b'9']
        )
    {
        Err(Diagnostic::new(DiagKind::ThemeInvalidId).arg("id", &id))
    } else {
        Ok(())
    }
}
impl ThemeFile {
    pub fn id(&self) -> &str {
        &self.id
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn fields(&self) -> &[Field] {
        &self.fields
    }
    pub fn tokens(&self) -> &ThemeSettings {
        &self.tokens
    }
}
impl Field {
    pub fn kind(&self) -> &str {
        &self.kind
    }
    pub fn bounds(&self) -> (Option<f64>, Option<f64>, Option<f64>) {
        (self.min, self.max, self.step)
    }
}
pub fn free(f: &ThemeFile, k: &str) -> Result<(), Diagnostic> {
    let v = f
        .tokens
        .get(k)
        .ok_or_else(|| Diagnostic::new(DiagKind::TokenUnknown).arg("k", &k))?;
    if let Some(owner) = v.get("setting").and_then(Value::as_str).or_else(|| {
        f.fields
            .iter()
            .find(|x| {
                x.options
                    .iter()
                    .chain(&x.presets)
                    .any(|o| o.tokens.contains_key(k))
            })
            .map(|x| x.key.as_str())
    }) {
        return Err(Diagnostic::new(DiagKind::TokenNotFree).arg("owner", &owner));
    }
    Ok(())
}
pub fn merge(parent: &ThemeFile, p: &ThemePatch) -> Result<ThemeFile, Diagnostic> {
    valid_id(&p.id)?;
    merge_checked(parent, p)
}
pub(super) fn merge_checked(parent: &ThemeFile, p: &ThemePatch) -> Result<ThemeFile, Diagnostic> {
    if p.format_version != 2 {
        return Err(Diagnostic::new(DiagKind::ThemeVersion));
    }
    if p.name.trim().is_empty() {
        return Err(Diagnostic::new(DiagKind::ThemeName));
    }
    if p.extends != parent.id {
        return Err(Diagnostic::new(DiagKind::ParentMismatch)
            .arg("first", &p.extends)
            .arg("second", &p.id));
    }
    let mut f = parent.clone();
    f.id = p.id.clone();
    f.name = p.name.clone();
    for (k, v) in &p.tokens {
        free(parent, k)?;
        if v.is_object() {
            return Err(Diagnostic::new(DiagKind::SimpleValue).arg("k", &k));
        }
        f.tokens.insert(k.clone(), v.clone());
    }
    let mut seen = HashSet::new();
    for a in &p.fields {
        if !seen.insert(&a.key) {
            return Err(Diagnostic::new(DiagKind::DuplicateField).arg("first", &a.key));
        }
        let x = f
            .fields
            .iter_mut()
            .find(|x| x.key == a.key)
            .ok_or_else(|| Diagnostic::new(DiagKind::MissingField).arg("first", &a.key))?;
        if a.label.is_some() || a.label_id.is_some() {
            x.label_id = a.label_id.clone();
        }
        if let Some(l) = &a.label {
            x.label = l.clone()
        }
        if let Some(d) = &a.default {
            x.default = d.clone()
        }
        let owned: HashSet<_> = x
            .options
            .iter()
            .chain(&x.presets)
            .flat_map(|o| o.tokens.keys().cloned())
            .collect();
        if let Some(r) = &a.presets {
            x.presets = r.clone()
        }
        for (k, b) in a.options.iter().flatten() {
            let o = x
                .options
                .iter_mut()
                .find(|o| o.value == *k)
                .ok_or_else(|| {
                    Diagnostic::new(DiagKind::MissingOption)
                        .arg("first", &a.key)
                        .arg("k", &k)
                })?;
            if b.label.is_some() || b.label_id.is_some() {
                o.label_id = b.label_id.clone();
            }
            if let Some(l) = &b.label {
                o.label = l.clone()
            }
            if let Some(t) = &b.tokens {
                o.tokens = t.clone()
            }
        }
        if x.options
            .iter()
            .chain(&x.presets)
            .any(|o| o.tokens.keys().any(|k| !owned.contains(k)))
        {
            return Err(Diagnostic::new(DiagKind::ForeignToken).arg("first", &a.key));
        }
    }
    for x in &p.define {
        for k in x
            .options
            .iter()
            .chain(&x.presets)
            .flat_map(|o| o.tokens.keys())
        {
            free(parent, k)?;
            if p.tokens.contains_key(k) {
                return Err(Diagnostic::new(DiagKind::DuplicateToken).arg("k", &k));
            }
        }
        f.fields.push(x.clone())
    }
    check(f)
}
impl Background {
    pub fn validate(&self) -> Result<(), Diagnostic> {
        if match self {
            Self::Solid { color } => hex(color).is_some(),
            Self::Washes { base, layers } => {
                hex(base).is_some()
                    && layers.len() <= 6
                    && layers
                        .iter()
                        .all(|(a, c)| a.is_finite() && hex(c).is_some())
            }
            Self::Image { path, .. } => {
                return if path.starts_with("images/") && relative(path) {
                    Ok(())
                } else {
                    Err(Diagnostic::new(DiagKind::ImageFolder).arg("path", &path))
                };
            }
        } {
            Ok(())
        } else {
            Err(Diagnostic::new(DiagKind::Background))
        }
    }
    pub fn load(
        &self,
        folder: &std::path::Path,
        b: &mut Budget,
    ) -> Result<Option<iced::widget::image::Handle>, Diagnostic> {
        self.validate()?;
        let Self::Image { path, .. } = self else {
            return Ok(None);
        };
        let data = read_bounded(folder, path, IMAGE_LIMIT, b)?;
        let mut reader = image::ImageReader::new(std::io::Cursor::new(&data))
            .with_guessed_format()
            .map_err(|e| {
                Diagnostic::new(DiagKind::ImageFormat)
                    .arg("path", &path)
                    .detail(e)
            })?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(IMAGE_SIDE);
        limits.max_image_height = Some(IMAGE_SIDE);
        limits.max_alloc = Some(128 << 20);
        reader.limits(limits);
        let (w, h) = reader.into_dimensions().map_err(|e| {
            Diagnostic::new(DiagKind::ImageRead)
                .arg("path", &path)
                .detail(e)
        })?;
        if w > IMAGE_SIDE || h > IMAGE_SIDE {
            return Err(Diagnostic::new(DiagKind::ImageTooLarge).arg("path", &path));
        }
        Ok(Some(iced::widget::image::Handle::from_bytes(data)))
    }
}
