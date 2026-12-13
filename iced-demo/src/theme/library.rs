use super::*;
use std::{
    fs,
    path::{Path, PathBuf},
};
pub fn user_dir() -> Option<PathBuf> {
    Some(crate::settings_store::config_root()?.join("themes"))
}
#[derive(Clone, Debug, Default)]
pub struct Assets {
    pub translations: Vec<(String, Arc<fluent_bundle::FluentResource>)>,
    pub translation_warnings: Vec<Diagnostic>,
    pub strings: Vec<(String, Sourced<String>)>,
    pub images: BTreeMap<String, iced::widget::image::Handle>,
    pub overrides: Vec<(Icon, Vec<u8>)>,
    pub loaded_fonts: ThemeFonts,
    pub fonts: BTreeMap<String, Sourced<String>>,
    pub icons: BTreeMap<String, Sourced<String>>,
    pub backgrounds: BTreeMap<String, Sourced<Background>>,
}
#[derive(Clone, Debug)]
pub struct Loaded {
    pub file: ThemeFile,
    pub assets: Assets,
    pub errors: Vec<Diagnostic>,
}
#[derive(Clone, Debug, Default)]
pub struct Library {
    pub generation: u64,
    invalid: BTreeMap<String, (String, Diagnostic)>,
    entries: BTreeMap<String, Sourced<ThemePatch>>,
}
pub fn plain(p: &Path) -> Result<(), Diagnostic> {
    let m = p
        .symlink_metadata()
        .map_err(|e| Diagnostic::new(DiagKind::FileRead).detail(e))?;
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        if m.file_attributes() & 1024 != 0 {
            return Err(Diagnostic::new(DiagKind::FileLink));
        }
    }
    if m.is_symlink() {
        return Err(Diagnostic::new(DiagKind::FileLink));
    }
    Ok(())
}
pub fn read_patch(p: &Path) -> Result<ThemePatch, Diagnostic> {
    decode(&manifest(p)?)
}
fn manifest(p: &Path) -> Result<Vec<u8>, Diagnostic> {
    plain(p)?;
    plain(&p.join("theme.json"))?;
    read_bounded(p, "theme.json", THEME_LIMIT, &mut Budget::new())
}
fn decode(bytes: &[u8]) -> Result<ThemePatch, Diagnostic> {
    let a: ThemePatch = serde_json::from_slice(&bytes).map_err(|e| {
        Diagnostic::new(DiagKind::Manifest)
            .arg("first", &e.line())
            .arg("second", &e.column())
    })?;
    valid_id(&a.id)?;
    Ok(a)
}
impl Library {
    pub fn scan(dirs: &[PathBuf]) -> (Self, Vec<Diagnostic>) {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        let mut l = Self::default();
        l.generation = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        l.entries.insert(
            "arcanix-light".into(),
            Sourced {
                folder: Default::default(),
                value: serde_json::from_str(include_str!("light.json")).unwrap(),
            },
        );
        let mut errors = vec![];
        for root in dirs {
            if !root.exists() {
                continue;
            }
            let dirs = match fs::read_dir(root) {
                Ok(d) => d,
                Err(e) => {
                    errors.push(Diagnostic::new(DiagKind::FileRead).detail(e));
                    continue;
                }
            };
            for entry in dirs.flatten() {
                let folder = entry.path();
                if !folder.is_dir() {
                    continue;
                }
                let bytes = match manifest(&folder) {
                    Ok(b) => b,
                    Err(e) => {
                        errors.push(e.context(folder.display()));
                        continue;
                    }
                };
                match decode(&bytes) {
                    Ok(p)
                        if folder.file_name() == Some(p.id.as_ref())
                            && !l.entries.contains_key(&p.id) =>
                    {
                        l.entries.insert(p.id.clone(), Sourced { folder, value: p });
                    }
                    Ok(_) => errors.push(
                        Diagnostic::new(DiagKind::DuplicateId).arg("first", &folder.display()),
                    ),
                    Err(e) => {
                        #[derive(Deserialize)]
                        struct Header {
                            id: String,
                            extends: String,
                        }
                        if let Ok(h) = serde_json::from_slice::<Header>(&bytes)
                            && valid_id(&h.id).is_ok()
                            && folder.file_name() == Some(h.id.as_ref())
                        {
                            l.invalid.insert(h.id, (h.extends, e.clone()));
                        }
                        errors.push(e.context(folder.display()))
                    }
                }
            }
        }
        (l, errors)
    }
    pub fn ids(&self) -> Vec<&str> {
        BUILTIN
            .into_iter()
            .chain(
                self.entries
                    .keys()
                    .map(String::as_str)
                    .filter(|k| !BUILTIN.contains(k)),
            )
            .collect()
    }
    pub fn folder(&self, id: &str) -> Option<&Path> {
        if BUILTIN.contains(&id) {
            return None;
        }
        Some(&self.entries.get(id)?.folder)
    }
    pub fn patch(&self, id: &str) -> Option<&ThemePatch> {
        Some(&self.entries.get(id)?.value)
    }
    pub fn load<'a>(&'a self, mut id: &'a str) -> Loaded {
        let mut out = Loaded {
            file: base().clone(),
            assets: Assets::default(),
            errors: vec![],
        };
        let mut chain = vec![];
        let mut seen = HashSet::new();
        while id != "arcanix" {
            if !seen.insert(id) {
                chain.push(id);
                out.errors.push(
                    Diagnostic::new(DiagKind::ThemeCycle).arg("first", &chain.join(" \u{2192} ")),
                );
                return out;
            }
            let Some(p) = self.patch(id) else {
                if let Some((parent, reason)) = self.invalid.get(id) {
                    out.errors.push(reason.clone().context(id));
                    chain.clear();
                    id = parent;
                    continue;
                }
                out.errors
                    .push(Diagnostic::new(DiagKind::ThemeUnknownParent).arg("id", &id));
                return out;
            };
            chain.push(id);
            id = &p.extends;
        }
        for id in chain.into_iter().rev() {
            let e = &self.entries[id];
            if let Err(err) = out.apply(&e.value, &e.folder) {
                out.errors.push(err.context(id));
                break;
            }
        }
        if intern(out.file.tokens["font.family"].as_str().unwrap_or_default()).is_none() {
            out.errors.push(Diagnostic::new(DiagKind::FontLimit))
        }
        out
    }
}
impl Loaded {
    pub fn apply(&mut self, p: &ThemePatch, folder: &Path) -> Result<(), Diagnostic> {
        self.apply_with_budget(p, folder, &mut Budget::new())
    }
    pub fn apply_with_budget(
        &mut self,
        p: &ThemePatch,
        folder: &Path,
        budget: &mut Budget,
    ) -> Result<(), Diagnostic> {
        if !folder.as_os_str().is_empty() {
            budget.bind(folder)?;
            budget.check_folder(folder)?;
        }
        self.file = if folder.as_os_str().is_empty() && p.id == "arcanix-light" {
            super::patch::merge_checked(&self.file, p)?
        } else {
            merge(&self.file, p)?
        };

        for (tag, paths) in &p.strings {
            for path in paths {
                let warning = || {
                    Diagnostic::new(DiagKind::ThemeStrings).arg("path", folder.join(path).display())
                };
                let bytes = match read_bounded(folder, path, 512 << 10, budget) {
                    Ok(bytes) => bytes,
                    Err(e) if budget.capturing_files() => return Err(e),
                    Err(_) => {
                        self.assets.translation_warnings.push(warning());
                        continue;
                    }
                };
                if let (Some(locale), Ok(src)) =
                    (crate::i18n::theme_tag(tag), String::from_utf8(bytes))
                {
                    let (resource, bad) = crate::i18n::theme_resource(&src);
                    if bad {
                        self.assets.translation_warnings.push(warning());
                    }
                    self.assets
                        .translations
                        .push((locale.to_string(), Arc::new(resource)));
                } else {
                    self.assets.translation_warnings.push(warning());
                }
                self.assets.strings.push((
                    tag.clone(),
                    Sourced {
                        folder: folder.into(),
                        value: path.clone(),
                    },
                ));
            }
        }
        for (k, v) in &p.icons {
            let Some(i) = Icon::from_name(k) else {
                self.errors
                    .push(Diagnostic::new(DiagKind::UnknownIcon).arg("k", &k));
                continue;
            };
            match read_bounded(folder, v, SVG_LIMIT, budget).and_then(|b| safe_svg(&b).map(|_| b)) {
                Ok(data) => {
                    self.assets.overrides.retain(|(old, _)| *old != i);
                    self.assets.overrides.push((i, data))
                }
                Err(e) => {
                    self.errors.push(e.context(format!("{k} {v}")));
                    continue;
                }
            }
            self.assets.icons.insert(
                k.clone(),
                Sourced {
                    folder: folder.into(),
                    value: v.clone(),
                },
            );
        }
        for (k, v) in &p.backgrounds {
            if !matches!(k.as_str(), "window" | "card" | "example") {
                self.errors
                    .push(Diagnostic::new(DiagKind::UnknownBackground).arg("k", &k));
                continue;
            }
            match v.load(folder, budget) {
                Ok(handle) => {
                    if let Some(h) = handle {
                        self.assets.images.insert(k.clone(), h);
                    }
                    self.file.backgrounds.insert(k.clone(), v.clone());
                    self.assets.backgrounds.insert(
                        k.clone(),
                        Sourced {
                            folder: folder.into(),
                            value: v.clone(),
                        },
                    );
                }
                Err(e) => self.errors.push(e.context(k)),
            }
        }
        let mut local = Assets::default();
        for (k, v) in &p.fonts {
            local.fonts.insert(
                k.clone(),
                Sourced {
                    folder: folder.into(),
                    value: v.clone(),
                },
            );
        }
        let fonts = load_fonts(&local, budget);
        self.errors.extend(fonts.errors);
        for (k, v) in fonts.families {
            self.assets.fonts.insert(
                k.clone(),
                local
                    .fonts
                    .get(&k)
                    .or_else(|| local.fonts.get("*"))
                    .unwrap()
                    .clone(),
            );
            self.assets.loaded_fonts.families.insert(k, v);
        }
        self.assets.loaded_fonts.bytes.extend(fonts.bytes);
        Ok(())
    }
}
impl ArcanixTheme {
    pub fn from_loaded(l: &Loaded, s: ThemeSettings) -> Result<Self, Diagnostic> {
        Self::with_assets(l.file.clone(), Arc::new(l.assets.clone()), s)
    }
    pub fn with_assets(
        file: ThemeFile,
        assets: Arc<Assets>,
        s: ThemeSettings,
    ) -> Result<Self, Diagnostic> {
        let mut t = Self::from_file(file, s)?;
        if !assets.overrides.is_empty() {
            t.icons = icons(t.n("icon.stroke"), &assets.overrides)
        }
        t.assets = assets;
        Ok(t)
    }
}
