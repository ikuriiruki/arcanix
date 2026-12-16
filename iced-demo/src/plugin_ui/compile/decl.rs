use super::*;
use serde::de::{Deserializer, MapAccess, Visitor};
use std::fmt;

pub(super) fn ident(name: &str) -> bool {
    name.as_bytes()
        .first()
        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub(super) fn reserved(name: &str) -> bool {
    ROOTS_ALL.contains(&name)
        || matches!(
            name,
            stringify!(true)
                | stringify!(false)
                | stringify!(none)
                | stringify!(True)
                | stringify!(False)
                | stringify!(None)
        )
}

/// Local values and Fluent argument maps must not silently overwrite an
/// earlier key (including an escaped spelling of the same key).
pub(super) fn object(s: &str) -> Option<BTreeMap<String, Value>> {
    struct Unique;
    impl<'de> Visitor<'de> for Unique {
        type Value = BTreeMap<String, Value>;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("{}")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut out = BTreeMap::new();
            while let Some((key, value)) = map.next_entry()? {
                if out.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom("{}"));
                }
            }
            Ok(out)
        }
    }
    let mut d = serde_json::Deserializer::from_str(s);
    let result = d.deserialize_map(Unique).ok()?;
    d.end().ok()?;
    Some(result)
}

fn parse_type(s: &str) -> Option<LocalType> {
    match s {
        stringify!(bool) => Some(LocalType::Bool),
        stringify!(number) => Some(LocalType::Number),
        stringify!(string) => Some(LocalType::String),
        _ => {
            let mut distinct = BTreeSet::new();
            let choices: Vec<_> = s.split('|').collect();
            if choices.len() < 2
                || choices
                    .iter()
                    .any(|v| v.trim().is_empty() || !distinct.insert(*v))
            {
                return None;
            }
            Some(LocalType::Enum(
                choices.into_iter().map(str::to_owned).collect(),
            ))
        }
    }
}

fn locals(root: &XNode, source: &Source) -> Check<Vec<LocalDecl>> {
    let (a, t) = (root.attr(stringify!(local)), root.attr(LOCAL_TYPES));
    let (values, types) = match (a, t) {
        (None, None) => return Ok(vec![]),
        (Some(a), Some(t)) => (a, t),
        (Some(a), None) | (None, Some(a)) => {
            return Err(source.site(a.range.clone()).report(UiLocalType));
        }
    };
    let invalid = |a: &XAttr| source.site(a.range.clone()).report(UiLocalType);
    let values_map = object(&values.value).ok_or_else(|| invalid(values))?;
    let types_map = object(&types.value).ok_or_else(|| invalid(types))?;
    if values_map.keys().ne(types_map.keys()) {
        return Err(invalid(types));
    }
    let mut out = vec![];
    for (key, init) in values_map {
        if !ident(&key) {
            return Err(invalid(values));
        }
        let ty = types_map[&key]
            .as_str()
            .and_then(parse_type)
            .ok_or_else(|| invalid(types))?;
        if !ty.accepts(&init) {
            return Err(invalid(values));
        }
        out.push(LocalDecl { key, ty, init });
    }
    Ok(out)
}

fn props(root: &XNode, source: &Source) -> Check<Vec<(String, PropType)>> {
    let Some(a) = root.attr(stringify!(props)) else {
        return Ok(vec![]);
    };
    if a.value.trim().is_empty() {
        return Ok(vec![]);
    }
    let error = |kind| source.site(a.range.clone()).report(kind);
    let mut names = BTreeSet::new();
    let mut out = vec![];
    for pair in a.value.split(',') {
        let (key, ty) = pair.split_once(':').ok_or_else(|| error(UiPropType))?;
        let key = key.trim();
        if reserved(key) {
            return Err(error(UiShadowedRoot));
        }
        if !ident(key) || !names.insert(key) {
            return Err(error(UiPropUnknown));
        }
        let ty = match ty.trim() {
            stringify!(bool) => PropType::Bool,
            stringify!(number) => PropType::Number,
            stringify!(string) => PropType::String,
            stringify!(array) => PropType::Array,
            stringify!(object) => PropType::Object,
            _ => return Err(error(UiPropType)),
        };
        out.push((key.into(), ty));
    }
    Ok(out)
}

pub(super) struct Unit<'a> {
    pub name: &'a str,
    pub source: Source<'a>,
    pub root: XNode,
    pub kind: WindowKind,
    pub local: Vec<LocalDecl>,
    pub props: Vec<(String, PropType)>,
}

fn read<'a>(
    files: &'a PackageFiles,
    file: &str,
    name: &'a str,
    kind: WindowKind,
    paths: &mut graph::CallPaths<'a>,
) -> Check<Unit<'a>> {
    let bytes = files
        .files
        .get(file)
        .ok_or_else(|| Report::new(FileRead, file))?;
    let text = std::str::from_utf8(bytes).map_err(|_| Report::new(UiXml, file))?;
    let root = parse_xml(file, text).map_err(|mut r| r.remove(0))?;
    paths.note(name, kind, &root);
    let source = Source::new(file, name, text);
    let root_error = |kind| source.site(root.range.clone()).report(kind);
    let expected = if kind == WindowKind::Component {
        stringify!(component)
    } else {
        stringify!(window)
    };
    let spec = root_element(&root.name)
        .filter(|r| r.name == expected)
        .ok_or_else(|| root_error(UiRoot))?;
    for a in &root.attrs {
        let error = |kind| source.site(a.range.clone()).report(kind);
        let slot = spec
            .attr(&a.name)
            .ok_or_else(|| error(UiUnknownAttribute))?;
        if !slot.accepts_literal(&a.value) {
            return Err(error(match slot.name {
                stringify!(format) => UiFormatUnsupported,
                stringify!(local) | LOCAL_TYPES => UiLocalType,
                _ => UiRoot,
            }));
        }
    }
    if spec
        .attrs
        .iter()
        .any(|slot| slot.required && root.attr(slot.name).is_none())
    {
        return Err(root_error(UiMissingAttribute));
    }
    if !spec.accepts_count(root.children.len()) {
        return Err(root_error(UiChildren));
    }
    if kind == WindowKind::Component {
        if root.attr(stringify!(name)).is_none_or(|a| a.value != name)
            || element(name).is_some()
            || root_element(name).is_some()
            || !name
                .as_bytes()
                .first()
                .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
        {
            return Err(root_error(UiRoot));
        }
    } else if root
        .attr(stringify!(kind))
        .is_none_or(|a| a.value != kind.name())
    {
        return Err(root_error(UiRoot));
    }
    let local = locals(&root, &source)?;
    let props = props(&root, &source)?;
    Ok(Unit {
        name,
        source,
        root,
        kind,
        local,
        props,
    })
}

pub(super) fn units<'a>(
    files: &'a PackageFiles,
    reports: &mut Vec<Report>,
    paths: &mut graph::CallPaths<'a>,
) -> Vec<Unit<'a>> {
    let ui = &files.manifest.ui;
    let mut units = vec![];
    let mut add = |file: &str, name: &'a str, kind| {
        if kind == WindowKind::Window && matches!(name, stringify!(popup) | stringify!(settings)) {
            reports.push(Report::new(UiRoot, file));
            return;
        }
        match read(files, file, name, kind, paths) {
            Ok(unit) => units.push(unit),
            Err(mut r) => {
                if r.component_path.is_empty() {
                    r.component_path.push(name.into());
                }
                reports.push(r);
            }
        }
    };
    if let Some(file) = &ui.popup {
        add(file, stringify!(popup), WindowKind::Popup);
    }
    for (name, file) in &ui.windows {
        add(file, name, WindowKind::Window);
    }
    if let Some(file) = &ui.settings {
        add(file, stringify!(settings), WindowKind::Settings);
    }
    for file in files.files.keys() {
        if let Some(name) = component_name(file) {
            add(file, name, WindowKind::Component);
        }
    }
    units
}

pub(super) fn component_name(file: &str) -> Option<&str> {
    file.strip_prefix(COMPONENTS)
        .and_then(|f| f.strip_suffix(XML))
}
