use super::*;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
struct PreviewCache {
    generation: u64,
    parent: Loaded,
    assets: std::sync::Arc<Assets>,
    warnings: Vec<Diagnostic>,
    backgrounds: std::collections::BTreeMap<String, Background>,
}
pub struct State {
    cache: Option<PreviewCache>,
    pub rendered: ArcanixTheme,
    pending: Option<(ArcanixTheme, usize)>,
    generation: u64,
    selected: usize,
    picker: Option<String>,
    pub path: String,
    pub draft: std::collections::BTreeMap<String, String>,
    pub wheel: menu::Wheel,
    pub patch: ThemePatch,
    pub origin: Option<PathBuf>, /* folder it was opened from */
    pub group: Group,
    pub preview: Preview,
    pub error: Option<Diagnostic>,
    pub dir: Option<PathBuf>,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Group {
    Colors,
    Type,
    Shapes,
    Motion,
    Menu,
    Background,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Preview {
    Foundations,
    Controls,
    Menu,
    Examples,
}
#[derive(Clone, Debug)]
pub enum Action {
    Select(usize),
    Picker(String),
    Channel(String, usize, u8),
    Path(String),
    Draft(String, String, Box<Action>),
    New(String),
    Open(String),
    Pick(Group),
    Show(Preview),
    Set(String, Value),
    Reset(String),
    ResetField(String),
    Field(FieldPatch),
    Background(String, Option<Background>),
    Id(String),
    Name(String),
    Save,
    Import(String),
    Export(String),
}

type Result<T> = std::result::Result<T, Diagnostic>;
fn fresh(parent: &str, name: &str) -> ThemePatch {
    serde_json::from_value(json!({"id":"my-theme","name":name,"formatVersion":2,"extends":parent}))
        .unwrap()
}
impl State {
    pub fn new(t: &ArcanixTheme, errors: Vec<Diagnostic>, default_name: String) -> Self {
        Self {
            cache: None,
            rendered: t.clone(),
            pending: None,
            generation: 0,
            selected: 0,
            picker: None,
            patch: fresh(t.file().id(), &default_name),
            origin: None,
            dir: gallery_dir(),
            group: Group::Colors,
            preview: Preview::Foundations,
            error: errors.into_iter().next(),
            path: String::new(),
            draft: Default::default(),
            wheel: Default::default(),
        }
    }
    pub fn changed(&self, k: &str) -> bool {
        self.patch.tokens.get(k).is_some_and(|v| {
            !self
                .cache
                .as_ref()
                .map(|c| &c.parent.file)
                .unwrap_or_else(|| base())
                .tokens()
                .get(k)
                .is_some_and(|b| same(v, b))
        })
    }
    pub fn group_of(k: &str) -> Group {
        if k.starts_with("font.") {
            Group::Type
        } else if k.starts_with("motion.") {
            Group::Motion
        } else if k.starts_with("menu.") {
            Group::Menu
        } else if ArcanixTheme::default().colors().any(|(x, _)| x == k) || k == "mode" {
            Group::Colors
        } else {
            Group::Shapes
        }
    }
    pub fn diff(&self, l: &Library) -> ThemePatch {
        let mut p = self.patch.clone();
        let parent = l.load(&p.extends).file;
        p.tokens
            .retain(|k, v| !parent.tokens().get(k).is_some_and(|b| same(b, v)));
        p.backgrounds.retain(|k, v| {
            matches!(v, Background::Image { .. }) || parent.backgrounds.get(k) != Some(v)
        });
        p.fields.retain_mut(|a| {
            let Some(f) = parent.fields().iter().find(|f| f.key == a.key) else {
                return true;
            };
            if a.default.as_ref().is_some_and(|v| same(v, &f.default)) {
                a.default = None
            }
            if f.label_id.is_none() && a.label.as_ref() == Some(&f.label) {
                a.label = None
            }
            if serde_json::to_value(&a.presets).unwrap()
                == serde_json::to_value(&f.presets).unwrap()
            {
                a.presets = None
            }
            if let Some(opts) = &mut a.options {
                opts.retain(|k, o| {
                    if let Some(old) = f.options.iter().find(|x| x.value == *k) {
                        if old.label_id.is_none() && o.label.as_ref() == Some(&old.label) {
                            o.label = None
                        }
                        if o.tokens.as_ref() == Some(&old.tokens) {
                            o.tokens = None
                        }
                    }
                    o.label_id.is_some() || o.label.is_some() || o.tokens.is_some()
                });
                if opts.is_empty() {
                    a.options = None
                }
            }
            a.default.is_some()
                || a.presets.is_some()
                || a.options.is_some()
                || a.label_id.is_some()
                || a.label.is_some()
        });
        p
    }
    fn preview(&mut self, l: &Library, reload: bool) -> Result<ArcanixTheme> {
        let mut p = self.patch.clone();
        p.id = "preview".into();
        p.name = "Preview".into(); // i18n-ignore: Internal identifier or build setting.
        let new_parent = self
            .cache
            .as_ref()
            .is_none_or(|c| c.generation != l.generation || c.parent.file.id() != p.extends);
        let file = if new_parent || reload {
            let parent = if new_parent {
                l.load(&p.extends)
            } else {
                self.cache.as_ref().unwrap().parent.clone()
            };
            let mut a = parent.clone();
            a.apply(&p, self.origin.as_deref().unwrap_or(Path::new("")))?;
            self.cache = Some(PreviewCache {
                generation: l.generation,
                parent,
                assets: std::sync::Arc::new(a.assets),
                warnings: a.errors,
                backgrounds: a.file.backgrounds.clone(),
            });
            a.file
        } else {
            let c = self.cache.as_ref().unwrap();
            let mut file = merge(&c.parent.file, &p)?;
            for (k, bg) in &p.backgrounds {
                if matches!(bg, Background::Image { .. }) {
                    if let Some(value) = c.backgrounds.get(k) {
                        let current = if c.assets.images.contains_key(k)
                            && c.assets.backgrounds.get(k).is_some_and(|s| {
                                s.folder == self.origin.clone().unwrap_or_default()
                            }) {
                            bg
                        } else {
                            value
                        };
                        file.backgrounds.insert(k.clone(), current.clone());
                    }
                } else {
                    file.backgrounds.insert(k.clone(), bg.clone());
                }
            }
            file
        };
        let c = self.cache.as_ref().unwrap();
        if !c.warnings.is_empty() {
            self.error = c.warnings.first().cloned()
        }
        ArcanixTheme::with_assets(file, c.assets.clone(), Default::default())
    }
    pub fn update(
        &mut self,
        a: Action,
        l: &mut Library,
        locale: &Localiser,
    ) -> Option<ArcanixTheme> {
        let refresh = !matches!(
            a,
            Action::Picker(_)
                | Action::Pick(_)
                | Action::Show(_)
                | Action::Select(_)
                | Action::Id(_)
                | Action::Name(_)
                | Action::Path(_)
                | Action::Export(_)
        );
        let old = self.patch.clone();
        let origin = self.origin.clone();
        let reload = matches!(
            a,
            Action::Open(_) | Action::New(_) | Action::Import(_) | Action::Save
        );
        self.error = None;
        let result = self.act(a, l, locale).and_then(|_| {
            if refresh {
                self.preview(l, reload || image_paths(&old) != image_paths(&self.patch))
                    .map(Some)
            } else {
                Ok(None)
            }
        });
        match result {
            Ok(t) => t,
            Err(e) => {
                self.patch = old;
                self.origin = origin;
                self.error = Some(e);
                None
            }
        }
    }
    fn act(&mut self, a: Action, l: &mut Library, locale: &Localiser) -> Result<()> {
        use Action::*;
        match a {
            Picker(k) => {
                self.picker = if self.picker.as_ref() == Some(&k) {
                    None
                } else {
                    Some(k)
                }
            }
            Channel(k, i, v) => {
                let mut rgba = self.rendered.c(&k).into_rgba8();
                rgba[i] = v;
                let [r, g, b, a] = rgba;
                let mut value = format!("#{r:02X}{g:02X}{b:02X}");
                if k == "accent" {
                    let mut f = self
                        .patch
                        .fields
                        .iter()
                        .find(|f| f.key == k)
                        .cloned()
                        .unwrap_or_default();
                    f.key = k;
                    f.default = Some(json!(value));
                    self.draft.remove("field-accent");
                    return self.act(Field(f), l, locale);
                }
                if a != 255 {
                    value.push_str(&format!("{a:02X}"))
                }
                self.draft.remove(&k);
                return self.act(Set(k, json!(value)), l, locale);
            }
            Select(i) => self.selected = i,
            Path(s) => self.path = s,
            Draft(k, v, a) => {
                self.draft.insert(k, v);
                return self.act(*a, l, locale);
            }
            New(id) => {
                self.patch = fresh(&id, &locale.t("editor-new-name", &[]));
                self.origin = None;
                self.draft.clear()
            }
            Open(id) => {
                if BUILTIN.contains(&id.as_str()) {
                    return self.act(New(id), l, locale);
                }
                self.patch = l
                    .patch(&id)
                    .ok_or(Diagnostic::new(DiagKind::MissingTheme))?
                    .clone();
                self.origin = l.folder(&id).map(std::path::Path::to_owned);
                self.draft.clear()
            }
            Id(id) => self.patch.id = id,
            Name(n) => self.patch.name = n,
            Pick(g) => self.group = g,
            Show(p) => self.preview = p,
            Set(k, v) => {
                self.patch.tokens.insert(k, v);
            }
            ResetField(k) => {
                if let Some(a) = self.patch.fields.iter_mut().find(|a| a.key == k) {
                    a.default = None
                }
                self.draft.remove(&format!("field-{k}"));
            }
            Reset(k) => {
                self.patch.tokens.remove(&k);
                self.draft.remove(&k);
            }
            Field(f) => {
                self.patch.fields.retain(|x| x.key != f.key);
                self.patch.fields.push(f);
            }
            Background(k, v) => {
                if !matches!(&v, Some(orbit_settings::theme::Background::Image { .. })) {
                    self.draft.remove(&format!("{k}-image"));
                }
                if let Some(v) = v {
                    v.validate()?;
                    self.patch.backgrounds.insert(k, v);
                } else {
                    self.patch.backgrounds.remove(&k);
                }
            }
            Import(path) => {
                let dir = self
                    .dir
                    .as_ref()
                    .ok_or(Diagnostic::new(DiagKind::MissingDirectory))?;
                let imported = import_chain(std::path::Path::new(&path), dir)?;
                self.origin = Some(dir.join(&imported.id));
                self.patch = imported;
                self.draft.clear();
                *l = Library::scan(std::slice::from_ref(dir)).0;
            }
            Save | Export(_) => {
                let origin = self.origin.clone();
                let p = self.diff(l);
                valid_id(&p.id)?;
                let mut ancestor = p.extends.as_str();
                let mut seen = std::collections::HashSet::new();
                while !BUILTIN.contains(&ancestor) {
                    if ancestor == p.id || !seen.insert(ancestor) {
                        return Err(Diagnostic::new(DiagKind::Cycle));
                    }
                    ancestor = &l
                        .patch(ancestor)
                        .ok_or(Diagnostic::new(DiagKind::ParentTheme))?
                        .extends;
                }
                let mut parent = l.load(&p.extends);
                let files = capture(
                    &mut parent,
                    &p,
                    origin.as_deref().unwrap_or(std::path::Path::new("")),
                    false,
                )?;
                if let Export(path) = a {
                    let dst = PathBuf::from(path);
                    let mut ancestors = vec![];
                    let mut id = p.extends.as_str();
                    while !BUILTIN.contains(&id) {
                        let patch = l.patch(id).ok_or(Diagnostic::new(DiagKind::Parent))?;
                        let folder = l
                            .folder(id)
                            .ok_or(Diagnostic::new(DiagKind::MissingFolder))?;
                        let mut loaded = l.load(&patch.extends);
                        let data = capture(&mut loaded, patch, folder, false)?;
                        ancestors.push((patch, data));
                        id = &patch.extends;
                    }
                    if files.keys().any(|k| {
                        k.split(['/', '\\'])
                            .next()
                            .is_some_and(|s| s.eq_ignore_ascii_case("parents"))
                    }) {
                        return Err(Diagnostic::new(DiagKind::ReservedFolder));
                    }
                    write(&p, files, &dst, false)?;
                    if !ancestors.is_empty() {
                        let root = dst.join("parents");
                        fs::create_dir(&root).map_err(err)?;
                        for (a, data) in ancestors {
                            write(a, data, &root.join(&a.id), false)?
                        }
                    }
                    return Ok(());
                }
                let dir = self
                    .dir
                    .as_ref()
                    .ok_or(Diagnostic::new(DiagKind::MissingDirectory))?;
                fs::create_dir_all(dir).map_err(err)?;
                plain(dir)?;
                let dst = dir.join(&p.id);
                write(&p, files, &dst, origin.as_ref() == Some(&dst))?;
                self.origin = Some(dst);
                self.patch = p;
                *l = Library::scan(std::slice::from_ref(dir)).0;
            }
        }
        Ok(())
    }
}
fn err(e: impl std::fmt::Display) -> Diagnostic {
    Diagnostic::new(DiagKind::SaveRefused).detail(e)
}
fn write(
    p: &ThemePatch,
    files: std::collections::BTreeMap<String, Vec<u8>>,
    dst: &Path,
    replace: bool,
) -> Result<()> {
    let data = serde_json::to_vec_pretty(p).map_err(err)?;
    if data.len() as u64 > THEME_LIMIT {
        return Err(Diagnostic::new(DiagKind::ThemeTooLarge));
    }
    if files.values().map(Vec::len).sum::<usize>() + data.len() > TOTAL_LIMIT as usize {
        return Err(Diagnostic::new(DiagKind::ThemeTooLarge));
    }
    let target = dst.join("theme.json");
    if replace {
        plain(dst)?;
        plain(&target)?;
        let old = target.metadata().map_err(err)?.len();
        if folder_budget(dst)?.saturating_sub(old) + data.len() as u64 > TOTAL_LIMIT {
            return Err(Diagnostic::new(DiagKind::ThemeTooLarge));
        }
    } else {
        fs::create_dir(dst).map_err(err)?;
        for (path, bytes) in files {
            let file = dst.join(path);
            fs::create_dir_all(file.parent().unwrap()).map_err(err)?;
            fs::File::create_new(file)
                .map_err(err)?
                .write_all(&bytes)
                .map_err(err)?;
        }
    }
    let mut tmp = tempfile::NamedTempFile::new_in(dst).map_err(err)?;
    tmp.write_all(&data).map_err(err)?;
    if replace {
        tmp.persist(target).map_err(err)?;
    } else {
        tmp.persist_noclobber(target).map_err(err)?;
    }
    Ok(())
}

pub const GROUPS: [Group; 6] = [
    Group::Colors,
    Group::Type,
    Group::Shapes,
    Group::Motion,
    Group::Menu,
    Group::Background,
];
pub const PREVIEWS: [Preview; 4] = [
    Preview::Foundations,
    Preview::Controls,
    Preview::Menu,
    Preview::Examples,
];
impl State {
    pub fn ready(&mut self, id: u64, ok: bool) {
        if id != self.generation {
            return;
        }
        if !ok {
            self.error = Some(Diagnostic::new(DiagKind::FontLoad));
            self.pending = None;
            return;
        }
        if let Some((_, left)) = &mut self.pending {
            *left -= 1;
            if *left == 0 {
                self.rendered = self.pending.take().unwrap().0
            }
        }
    }
    fn input<'a>(&'a self, k: String, value: &str, make: impl Fn(String) -> Action + 'a) -> El<'a> {
        let v = self.draft.get(&k).map(String::as_str).unwrap_or(value);
        text_input("", v)
            .on_input(move |s| Msg::Edit(Action::Draft(k.clone(), s.clone(), Box::new(make(s)))))
            .into()
    }
}
fn button(t: &ArcanixTheme, label: impl Into<String>, a: Action) -> El<'static> {
    let label = label.into();
    press(
        t,
        format!("editor-{a:?}"),
        t.text("body", label.to_owned()),
        Secondary,
        Some(Msg::Edit(a)),
    )
}
impl Gallery {
    pub fn edit(&mut self, a: Action) -> Task<Msg> {
        let s = &mut self.editor;
        let Some(t) = s.update(a, &mut self.library, &self.i18n) else {
            return Task::none();
        };
        if let Some((pending, _)) = &mut s.pending
            && pending.assets.loaded_fonts.bytes == t.assets.loaded_fonts.bytes
        {
            *pending = t;
            return Task::none();
        }
        s.generation += 1;
        let id = s.generation;
        let bytes = &t.assets.loaded_fonts.bytes;
        if bytes.is_empty() || bytes == &s.rendered.assets.loaded_fonts.bytes {
            s.pending = None;
            s.rendered = t;
            return Task::none();
        }
        let task =
            Task::batch(bytes.iter().cloned().map(move |data| {
                iced::font::load(data).map(move |r| Msg::FontReady(id, r.is_ok()))
            }));
        let n = bytes.len();
        s.pending = Some((t, n));
        task
    }
    pub fn editor_view(&self) -> El<'_> {
        let s = &self.editor;
        let t = &self.theme;
        let p = &s.patch;
        let edited = &s.rendered;
        let labels = self.i18n.with_theme(&edited.assets);
        let ids = self.library.ids();
        let i = s.selected.min(ids.len() - 1);
        let id = ids[i].to_owned();
        let count = ids.len();
        let mut top = iced::widget::column![
            row![
                iced::widget::tooltip(
                    button(t, "<", Action::Select((i + count - 1) % count)),
                    t.text("caption", self.tr("editor-previous")),
                    iced::widget::tooltip::Position::Top
                ),
                t.text("strong", id.clone()),
                iced::widget::tooltip(
                    button(t, ">", Action::Select((i + 1) % count)),
                    t.text("caption", self.tr("editor-next")),
                    iced::widget::tooltip::Position::Top
                ),
                button(t, self.tr("editor-open"), Action::Open(id.clone())),
                button(t, self.tr("editor-create-based-on"), Action::New(id)),
                t.text(
                    "caption",
                    self.i18n
                        .t("editor-base", &[("first", Arg::S(p.extends.clone()))])
                )
            ]
            .spacing(6)
            .align_y(Center),
            row![
                text_input("id", &p.id).on_input(|v| Msg::Edit(Action::Id(v))),
                text_input(&self.tr("editor-name"), &p.name)
                    .on_input(|v| Msg::Edit(Action::Name(v))),
                button(t, self.tr("editor-save"), Action::Save)
            ]
            .spacing(8),
            row![
                text_input(&self.tr("editor-folder"), &s.path)
                    .on_input(|v| Msg::Edit(Action::Path(v))),
                button(t, self.tr("editor-import"), Action::Import(s.path.clone())),
                button(t, self.tr("editor-export"), Action::Export(s.path.clone()))
            ]
            .spacing(8)
        ]
        .spacing(8);
        if let Some(e) = &s.error {
            top = top.push(
                t.text("body", self.i18n.diag(e))
                    .class(Some(t.c("level.critical"))),
            )
        }
        let mut left = iced::widget::column![].width(EDITOR_LEFT).spacing(10);
        for chunk in GROUPS.chunks(EDITOR_GROUPS) {
            let mut r = row![].spacing(4);
            for &g in chunk {
                r = r.push(press(
                    t,
                    format!("group{g:?}"),
                    t.text(
                        "body",
                        match g {
                            Group::Colors => self.tr("editor-colours"),
                            Group::Type => self.tr("editor-fonts"),
                            Group::Shapes => self.tr("editor-shapes"),
                            Group::Motion => self.tr("editor-motion"),
                            Group::Menu => self.tr("editor-menu"),
                            Group::Background => self.tr("editor-background"),
                        },
                    ),
                    Segment(s.group == g),
                    Some(Msg::Edit(Action::Pick(g))),
                ))
            }
            left = left.push(r)
        }
        if s.group == Group::Background {
            for k in ["window", "card", "example"] {
                left = left.push(s.background(t, k, self))
            }
        }
        for f in edited.file().fields() {
            if State::group_of(&f.key) != s.group {
                continue;
            }
            let patch = p
                .fields
                .iter()
                .find(|x| x.key == f.key)
                .cloned()
                .unwrap_or_else(|| FieldPatch {
                    key: f.key.clone(),
                    ..Default::default()
                });
            let change = move |v| {
                Action::Field(FieldPatch {
                    default: Some(v),
                    ..patch.clone()
                })
            };
            let mut label =
                row![t.text("strong", labels.label(f.label_id.as_deref(), &f.label))].spacing(8);
            if p.fields.iter().any(|a| {
                a.key == f.key
                    && a.default.as_ref().is_some_and(|v| {
                        !s.cache
                            .as_ref()
                            .and_then(|c| c.parent.file.fields().iter().find(|x| x.key == f.key))
                            .is_some_and(|old| same(&old.default, v))
                    })
            }) {
                label = label.push(t.text("body", "•")).push(button(
                    t,
                    self.tr("editor-reset"),
                    Action::ResetField(f.key.clone()),
                ))
            }
            left = left.push(label);
            match f.kind() {
                "color" => {
                    let v = f.default.as_str().unwrap();
                    let mut presets = row![].spacing(4);
                    for preset in f.presets.iter().take(6) {
                        let key = format!("field-{}", f.key);
                        presets = presets.push(iced::widget::tooltip(
                            press(
                                t,
                                format!("preset-{}-{}", f.key, preset.value),
                                Space::new(),
                                Swatch(hex(&preset.value).unwrap(), v == preset.value),
                                Some(Msg::Edit(Action::Draft(
                                    key,
                                    preset.value.clone(),
                                    Box::new(change(json!(preset.value))),
                                ))),
                            ),
                            t.text(
                                "caption",
                                labels.label(preset.label_id.as_deref(), &preset.label),
                            ),
                            iced::widget::tooltip::Position::Top,
                        ))
                    }
                    left = left.push(presets);
                    if f.key == "accent" && s.picker.as_ref() == Some(&f.key) {
                        left = left.push(s.channels(t, &f.key))
                    }
                    left = left.push(
                        row![
                            iced::widget::tooltip(
                                press(
                                    t,
                                    format!("pick-{}", f.key),
                                    Space::new(),
                                    Swatch(hex(v).unwrap(), false),
                                    Some(Msg::Edit(Action::Picker(f.key.clone())))
                                ),
                                t.text("caption", self.tr("editor-colour")),
                                iced::widget::tooltip::Position::Top
                            ),
                            s.input(format!("field-{}", f.key), v, move |v| change(json!(v)))
                        ]
                        .spacing(8),
                    )
                }
                "enum" => {
                    let i = f
                        .options
                        .iter()
                        .position(|o| o.value == f.default)
                        .unwrap_or(0);
                    left = left.push(option_rows(
                        t,
                        format!("field-{}", f.key),
                        f.options
                            .iter()
                            .map(|o| labels.label(o.label_id.as_deref(), &o.label))
                            .collect(),
                        i,
                        move |i| Msg::Edit(change(json!(f.options[i].value))),
                    ))
                }
                "number" | "integer" => {
                    let (lo, hi, step) = f.bounds();
                    left = left.push(slider(
                        t,
                        format!("field-{}", f.key),
                        lo.unwrap() as f32,
                        hi.unwrap() as f32,
                        f.default.as_f64().unwrap() as f32,
                        step.unwrap_or(1.) as f32,
                        move |v| Msg::Edit(change(rounded(v, step.unwrap_or(1.)))),
                    ))
                }
                "boolean" => {
                    left = left.push(toggle(
                        t,
                        &format!("field-{}", f.key),
                        f.default.as_bool().unwrap(),
                        Msg::Edit(change(json!(!f.default.as_bool().unwrap()))),
                    ))
                }
                _ => {}
            }
        }
        left = left.push(t.text("title", self.tr("editor-all-tokens")));
        for (k, v) in edited.file().tokens() {
            if State::group_of(k) != s.group {
                continue;
            }
            let mut r = row![t.text("body", k.clone())].spacing(5);
            if s.changed(k) {
                r = r.push(t.text("body", "•")).push(button(
                    t,
                    self.tr("editor-reset"),
                    Action::Reset(k.clone()),
                ))
            }
            left = left.push(r);
            if let Err(owner) = free(edited.file(), k) {
                left = left.push(t.text("caption", format!("{v} · {}", self.i18n.diag(&owner))));
                continue;
            }
            let set = move |v| Msg::Edit(Action::Set(k.clone(), v));
            if let Some(n) = v.as_f64() {
                let b = base().tokens()[k].as_f64().unwrap_or(n) as f32;
                left = left.push(
                    row![
                        slider(
                            t,
                            format!("edit-{k}"),
                            0.,
                            (2. * b).max(1.),
                            n as f32,
                            if b < 10. { 0.1 } else { 1. },
                            move |x| set(rounded(x, if b < 10. { 0.1 } else { 1. }))
                        ),
                        t.text("value", self.i18n.n(n as f64, 1))
                    ]
                    .spacing(8),
                )
            } else if k == "mode" {
                left = left.push(segments(
                    t,
                    "mode",
                    vec![self.tr("editor-dark"), self.tr("editor-light")],
                    edited.light() as usize,
                    move |i| set(json!(["dark", "light"][i])),
                ))
            } else {
                let value = v
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| v.to_string());
                let mut r = row![].spacing(6);
                if let Some((_, c)) = edited.colors().find(|(name, _)| *name == k) {
                    r = r.push(iced::widget::tooltip(
                        press(
                            t,
                            format!("pick-{k}"),
                            Space::new(),
                            Swatch(c, false),
                            Some(Msg::Edit(Action::Picker(k.clone()))),
                        ),
                        t.text("caption", self.tr("editor-colour")),
                        iced::widget::tooltip::Position::Top,
                    ));
                    if s.picker.as_ref() == Some(k) {
                        left = left.push(s.channels(t, k))
                    }
                }
                left = left.push(
                    r.push(s.input(k.clone(), &value, move |v| Action::Set(k.clone(), json!(v)))),
                )
            }
        }
        let page = match s.preview {
            Preview::Foundations => self.foundations(edited),
            Preview::Controls => self.controls(edited),
            Preview::Menu => s.wheel.scaled_view(edited, 0.75, &self.i18n),
            Preview::Examples => self.examples(edited),
        };
        let preview = iced::widget::themer(
            Some(edited.clone()),
            backdrop(
                edited,
                "window",
                container(page).padding(10).width(Fill).into(),
            ),
        )
        .text_color(|t| t.c("text.primary"))
        .background(|t| t.c("window.solid").into());
        let right = iced::widget::column![
            option_rows(
                t,
                "preview".into(),
                [
                    self.tr("editor-foundations"),
                    self.tr("editor-controls"),
                    self.tr("editor-menu"),
                    self.tr("editor-examples")
                ]
                .to_vec(),
                PREVIEWS.iter().position(|p| *p == s.preview).unwrap(),
                |i| Msg::Edit(Action::Show(PREVIEWS[i]))
            ),
            layer(preview.into(), edited, true)
        ]
        .spacing(12)
        .width(Fill);
        top.push(row![scrollable(left).height(620).width(EDITOR_SCROLL), right].spacing(EDITOR_GAP))
            .into()
    }
}

impl State {
    fn background<'a>(&'a self, t: &ArcanixTheme, k: &'static str, g: &Gallery) -> El<'a> {
        use Background::*;
        let set = move |v| Action::Background(k.into(), Some(v));
        let mut c = iced::widget::column![
            row![
                t.text("strong", k),
                button(t, g.tr("editor-reset"), Action::Background(k.into(), None))
            ]
            .spacing(10),
            row![
                button(
                    t,
                    g.tr("editor-colour"),
                    set(Solid {
                        color: t.file().tokens()["example.base"].as_str().unwrap().into()
                    })
                ),
                button(
                    t,
                    g.tr("editor-layers"),
                    set(Washes {
                        base: t.file().tokens()["example.base"].as_str().unwrap().into(),
                        layers: vec![]
                    })
                ),
                button(
                    t,
                    g.tr("editor-photo"),
                    Action::Draft(
                        format!("{k}-image"),
                        String::new(),
                        Box::new(Action::Pick(Group::Background))
                    )
                )
            ]
            .spacing(5)
        ]
        .spacing(6);
        if self.draft.contains_key(&format!("{k}-image"))
            || matches!(self.rendered.file().backgrounds.get(k), Some(Image { .. }))
        {
            let (path, fit) = match self.rendered.file().backgrounds.get(k) {
                Some(Image { path, fit }) => (path.as_str(), *fit),
                _ => ("", Fit::Cover),
            };
            c = c
                .push(self.input(format!("{k}-image"), path, move |path| {
                    set(Image { path, fit })
                }))
                .push(segments(
                    t,
                    format!("{k}-fit"),
                    vec![g.tr("editor-fill"), g.tr("editor-fit")],
                    (fit == Fit::Contain) as usize,
                    move |i| {
                        Msg::Edit(set(Image {
                            path: path.into(),
                            fit: if i == 0 { Fit::Cover } else { Fit::Contain },
                        }))
                    },
                ))
        }
        match self.rendered.file().backgrounds.get(k) {
            Some(Solid { color }) => {
                c = c.push(self.input(format!("{k}-solid"), color, move |color| {
                    set(Solid { color })
                }))
            }
            Some(Washes { base, layers }) => {
                c = c.push(self.input(format!("{k}-base"), base, move |base| {
                    set(Washes {
                        base,
                        layers: layers.clone(),
                    })
                }));
                let update = move |layers| {
                    set(Washes {
                        base: base.clone(),
                        layers,
                    })
                };
                for (i, (a, col)) in layers.iter().enumerate() {
                    c = c.push(
                        row![
                            slider(t, format!("{k}-{i}"), -3.15, 3.15, *a, 0.01, move |v| {
                                let mut l = layers.clone();
                                l[i].0 = v;
                                Msg::Edit(update(l))
                            }),
                            self.input(format!("{k}-layer-{i}"), col, move |v| {
                                let mut l = layers.clone();
                                l[i].1 = v;
                                update(l)
                            })
                        ]
                        .spacing(5),
                    )
                }
                if layers.len() < 6 {
                    let mut l = layers.clone();
                    l.push((
                        0.,
                        t.file().tokens()["example.layer"].as_str().unwrap().into(),
                    ));
                    c = c.push(button(t, g.tr("editor-add-layer"), update(l)))
                }
                if !layers.is_empty() {
                    let mut l = layers.clone();
                    l.pop();
                    c = c.push(button(t, g.tr("editor-remove-layer"), update(l)))
                }
            }
            _ => {}
        }
        c.into()
    }
}
impl State {
    fn channels<'a>(&self, t: &ArcanixTheme, k: &'a str) -> El<'a> {
        let mut col = iced::widget::column![].spacing(3);
        for (i, v) in self.rendered.c(k).into_rgba8().into_iter().enumerate() {
            if k == "accent" && i == 3 {
                break;
            }
            col = col.push(
                row![
                    t.text("caption", ["R", "G", "B", "A"][i]),
                    slider(
                        t,
                        format!("channel-{k}-{i}"),
                        0.,
                        255.,
                        v as f32,
                        1.,
                        move |x| Msg::Edit(Action::Channel(k.into(), i, x as u8))
                    ),
                    t.text("value", v.to_string()).width(34)
                ]
                .spacing(6)
                .align_y(Center),
            )
        }
        col.into()
    }
}

fn image_paths(p: &ThemePatch) -> Vec<(&str, &str)> {
    p.backgrounds
        .iter()
        .filter_map(|(k, b)| match b {
            Background::Image { path, .. } => Some((k.as_str(), path.as_str())),
            _ => None,
        })
        .collect()
}
fn same(a: &Value, b: &Value) -> bool {
    a == b
        || a.as_f64()
            .zip(b.as_f64())
            .is_some_and(|(x, y)| (x - y).abs() < 1e-6)
        || a.as_str()
            .and_then(hex)
            .zip(b.as_str().and_then(hex))
            .is_some_and(|(x, y)| x == y)
}
fn rounded(x: f32, step: f64) -> Value {
    let v = ((x as f64 / step).round() * step * 1e6).round() / 1e6;
    if v.fract() == 0. {
        json!(v as i64)
    } else {
        json!(v)
    }
}

type Files = std::collections::BTreeMap<String, Vec<u8>>;
fn capture(parent: &mut Loaded, p: &ThemePatch, src: &Path, bundle_root: bool) -> Result<Files> {
    let mut b = if bundle_root {
        Budget::capturing_bundle_root()
    } else {
        Budget::capturing()
    };
    let before = parent.errors.len();
    parent.apply_with_budget(p, src, &mut b)?;
    if parent.errors.len() > before {
        return Err(parent.errors[before].clone());
    }
    Ok(b.into_files())
}
fn import_chain(src: &Path, dir: &Path) -> Result<ThemePatch> {
    let child = read_patch(src)?;
    let mut chain = vec![(child.clone(), src.to_owned())];
    let mut ids = std::collections::HashSet::from([child.id.clone()]);
    let parents = src.join("parents");
    let mut id = child.extends.clone();
    while !BUILTIN.contains(&id.as_str()) {
        valid_id(&id)?;
        if !ids.insert(id.clone()) {
            return Err(Diagnostic::new(DiagKind::Inheritance));
        }
        plain(&parents)?;
        let folder = parents.join(&id);
        let patch = read_patch(&folder)?;
        if patch.id != id {
            return Err(Diagnostic::new(DiagKind::FolderMismatch).arg("id", &id));
        }
        id = patch.extends.clone();
        chain.push((patch, folder));
    }
    fs::create_dir_all(dir).map_err(err)?;
    plain(dir)?;
    for key in ids {
        if dir.join(&key).try_exists().map_err(err)? || dir.join(&key).symlink_metadata().is_ok() {
            return Err(Diagnostic::new(DiagKind::ThemeExists).arg("key", &key));
        }
    }
    let mut loaded = Library::scan(&[]).0.load(&id);
    let mut verified = vec![];
    for (p, folder) in chain.into_iter().rev() {
        let data = capture(
            &mut loaded,
            &p,
            &folder,
            folder == src && !BUILTIN.contains(&child.extends.as_str()),
        )?;
        verified.push((p, data))
    }
    for (p, data) in verified {
        write(&p, data, &dir.join(&p.id), false)?
    }
    Ok(child)
}
