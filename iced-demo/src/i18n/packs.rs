use super::*;
use crate::theme::{Budget, DiagKind, plain, read_bounded};
use std::{collections::BTreeMap, path::Path};
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    format_version: u32,
    tag: String,
    name: String,
    extends: Option<String>,
    decimal: Option<char>,
    group: Option<char>,
}
struct Pack {
    name: String,
    parent: Tag,
    decimal: Option<char>,
    group: Option<char>,
    sources: Vec<(String, String)>,
}
#[derive(Default)]
pub struct PackSet(BTreeMap<Tag, Pack>, Vec<Diagnostic>);
pub(crate) fn tag(raw: &str) -> Option<Tag> {
    let t = raw.replace('_', "-").parse::<Tag>().ok()?;
    if raw.len() > 35
        || matches!(
            t.to_string().as_str(),
            "system" | "en-XA" | "con" | "prn" | "aux" | "nul"
        )
    {
        return None;
    }
    Some(t)
}

fn load(path: &Path) -> Result<(Tag, Pack), Diagnostic> {
    let manifest_error = || Diagnostic::new(DiagKind::PackManifest).detail(path.display());
    let limit = || Diagnostic::new(DiagKind::PackLimit).detail(path.display());
    plain(path).map_err(|_| manifest_error())?;
    let mut b = Budget::limited(4 << 20);
    let mut files = vec![];
    for (index, item) in std::fs::read_dir(path)
        .map_err(|_| manifest_error())?
        .enumerate()
    {
        if index >= 64 {
            return Err(limit());
        }
        let p = item.map_err(|_| manifest_error())?.path();
        plain(&p).map_err(|_| manifest_error())?;
        if !p.is_dir() {
            files.push(
                p.file_name()
                    .and_then(|n| n.to_str())
                    .ok_or_else(manifest_error)?
                    .to_owned(),
            );
        }
    }
    files.sort();
    let mut sources = vec![];
    let mut manifest = None;
    for file in files {
        let ftl = file.ends_with(".ftl");
        let json = file == "language.json";
        let bytes = read_bounded(
            path,
            &file,
            if json {
                65536
            } else if ftl {
                512 << 10
            } else {
                4 << 20
            },
            &mut b,
        )
        .map_err(|e| {
            if e.kind == DiagKind::FileTooBig {
                limit()
            } else {
                e.context(path.display())
            }
        })?;
        if json {
            manifest = serde_json::from_slice::<Manifest>(&bytes).ok()
        } else if ftl {
            sources.push((
                path.join(file).display().to_string(),
                String::from_utf8(bytes).map_err(|_| manifest_error())?,
            ))
        }
    }

    let m = manifest.ok_or_else(manifest_error)?;
    let folder = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(manifest_error)?;
    let invalid = || {
        Diagnostic::new(DiagKind::PackTag)
            .arg("tag", &m.tag)
            .arg("folder", folder)
    };
    let id = tag(&m.tag).ok_or_else(invalid)?;
    if Some(&id) != tag(folder).as_ref() || matches!(id.to_string().as_str(), "ru" | "en") {
        return Err(invalid());
    }
    let unsafe_char = |c: char| {
        c.is_control()
            || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    if m.name.chars().count() > 64
        || m.name.chars().any(unsafe_char)
        || m.decimal
            .is_some_and(|c| !matches!(c, '.' | ',' | '٫') || Some(c) == m.group)
        || m.format_version != 1
        || m.name.trim().is_empty()
        || m.group
            .is_some_and(|c| !matches!(c, ' ' | '\u{a0}' | '\u{202f}' | '.' | ',' | '\''))
    {
        return Err(manifest_error());
    }
    Ok((
        id,
        Pack {
            name: m.name,
            parent: tag(m.extends.as_deref().unwrap_or("en"))
                .ok_or_else(|| Diagnostic::new(DiagKind::PackChain).arg("tag", &m.tag))?,
            decimal: m.decimal,
            group: m.group,
            sources,
        },
    ))
}
impl PackSet {
    pub fn builtin() -> Self {
        Self::default()
    }
    pub fn installed() -> Self {
        crate::settings_store::config_root()
            .map(|r| Self::scan(&r.join("languages")))
            .unwrap_or_default()
    }
    pub fn tags(&self) -> Vec<Tag> {
        ["ru".parse().unwrap(), "en".parse().unwrap()]
            .into_iter()
            .chain(self.0.keys().cloned())
            .collect()
    }
    pub fn scan(dir: &Path) -> Self {
        let mut packs = Self::builtin();
        let mut warnings = vec![];
        if plain(dir).is_err() {
            return packs;
        }
        let mut paths = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .collect::<Vec<_>>();
        paths.sort();
        for p in paths {
            match load(&p) {
                Ok((id, pack)) if !packs.0.contains_key(&id) => {
                    packs.0.insert(id, pack);
                }
                Ok(_) => {
                    warnings.push(Diagnostic::new(DiagKind::PackDuplicate).detail(p.display()))
                }
                Err(e) => warnings.push(e),
            }
        }
        for id in packs.0.keys().cloned().collect::<Vec<_>>() {
            let mut cur = &id;
            let mut count = 0;
            while let Some(p) = packs.0.get(cur) {
                count += 1;
                if count > 8 {
                    break;
                }
                cur = &p.parent
            }
            if !matches!(cur.to_string().as_str(), "ru" | "en") {
                warnings.push(Diagnostic::new(DiagKind::PackChain).arg("tag", &id));
                packs.0.remove(&id);
            }
        }
        packs.1 = warnings;
        packs
    }
    pub(super) fn build(&self, selected: &str, os: &[String]) -> Localiser {
        let tags = self.tags();
        let mut warnings = self.1.clone();
        let active = if selected == "system" || tag(selected).is_some_and(|t| tags.contains(&t)) {
            selected
        } else {
            warnings.push(Diagnostic::new(DiagKind::LanguageUnavailable).arg("tag", selected));
            "system"
        };
        let mut chain = chain_for(active, os, &tags);
        for mut parent in chain.clone() {
            while let Some(p) = self.0.get(&parent) {
                parent = p.parent.clone();
                if !chain.contains(&parent) {
                    chain.insert(chain.len() - 1, parent.clone())
                }
            }
        }
        let mut decimal = None;
        let mut group = None;
        let mut langs = vec![];

        let mut origins = vec![];
        let mut remaining = vec![];
        let mut inherited = String::new();
        for id in chain.into_iter().rev() {
            let before = warnings.len();
            let mut b = Bundle::new(vec![id.clone()]);
            let (resource, files) = if let Some(p) = self.0.get(&id) {
                decimal = p.decimal.or(decimal);
                group = p.group.or(group);
                let mut dropped = vec![];
                let (resource, files) = filter_files(
                    p.sources.iter().map(|(f, s)| (f.as_str(), s.as_str())),
                    false,
                    &inherited,
                    &mut dropped,
                );
                warnings.extend(dropped);
                (resource, files)
            } else {
                let ru = id.to_string() == "ru";
                decimal = Some(if ru { ',' } else { '.' });
                group = Some(if ru { '\u{a0}' } else { ',' });
                let src = if ru {
                    include_str!("ru.ftl")
                } else {
                    include_str!("en.ftl")
                };
                let files = SCHEMA
                    .keys()
                    .map(|k| (k.to_string(), format!("{id}.ftl")))
                    .collect();
                (FluentResource::try_new(src.into()).unwrap(), files)
            };
            inherited = resource.source().to_owned();
            b.add_resource(std::sync::Arc::new(resource)).unwrap();
            remaining.push(std::cell::Cell::new(100 - (warnings.len() - before)));
            origins.push(files);
            langs.push((id, b));
        }
        langs.reverse();
        origins.reverse();
        remaining.reverse();
        if decimal == group {
            group = Some('\u{a0}')
        }
        let choices = tags
            .iter()
            .map(|t| {
                (
                    t.to_string(),
                    self.0.get(t).map(|p| format!("{} ({t})", p.name)),
                )
            })
            .collect();
        Localiser {
            origins,
            remaining,
            failed: Default::default(),
            runtime: Default::default(),
            langs,
            decimal: decimal.unwrap(),
            group: group.unwrap(),
            choices,
            warnings,
        }
    }
}
use fluent_syntax::ast::*;
fn valid(
    p: &Pattern<&str>,
    theme: bool,
    allowed: Option<&[&str]>,
    names: &std::collections::HashSet<(bool, &str)>,
) -> bool {
    let variable = |e: &InlineExpression<&str>| matches!(e,InlineExpression::VariableReference{id} if allowed.is_none_or(|a| a.contains(&id.name)));
    p.elements.iter().all(|e| match e {
        PatternElement::TextElement { .. } => true,
        PatternElement::Placeable {
            expression: Expression::Inline(i),
        } => {
            variable(i)
                || !theme
                    && match i {
                        InlineExpression::MessageReference {
                            id,
                            attribute: None,
                        } => names.contains(&(false, id.name)),
                        InlineExpression::TermReference {
                            id,
                            attribute: None,
                            arguments: None,
                        } => names.contains(&(true, id.name)),
                        _ => false,
                    }
                || !theme && matches!(i,InlineExpression::NumberLiteral{value} if value.len()<=12)
        }
        PatternElement::Placeable {
            expression: Expression::Select { selector, variants },
        } => {
            !theme
                && variable(selector)
                && variants.iter().all(|v| {
                    !matches!(v.key,VariantKey::NumberLiteral{value} if value.len()>12)
                        && valid(&v.value, theme, allowed, names)
                })
        }
    })
}
pub(super) fn filter(src: &str, theme: bool) -> (FluentResource, bool) {
    let mut d = vec![];
    let (r, _) = filter_files([("theme", src)].into_iter(), theme, "", &mut d);
    (r, !d.is_empty())
}
fn bounded(src: &str) -> bool {
    let mut depth = 0usize;
    let mut calls = 0usize;
    let mut variant = [false; 5];
    for (i, line) in src.lines().enumerate() {
        if i >= 10000 || line.len() > 4096 {
            return false;
        }
        let mut quoted = false;
        let mut escape = false;
        for c in line.chars() {
            if quoted {
                if escape {
                    escape = false
                } else if c == '\\' {
                    escape = true
                } else if c == '"' {
                    quoted = false
                }
                continue;
            }
            if depth > 0 && !variant[depth] && c == '"' {
                quoted = true;
                continue;
            }
            // Calls are outside the pack grammar. Avoid recursive argument parsing.
            if depth > 0 && !variant[depth] && c == '(' {
                calls += 1;
                if calls > 4 {
                    return false;
                }
            } else if depth > 0 && !variant[depth] && c == ')' {
                calls = calls.saturating_sub(1)
            }
            match c {
                ']' if depth > 0 && calls == 0 => variant[depth] = true,
                '{' => {
                    depth += 1;
                    if depth > 4 {
                        return false;
                    }
                    variant[depth] = false
                }
                '}' => depth = depth.saturating_sub(1),
                _ => {}
            }
            if depth == 0 {
                calls = 0
            }
        }
    }
    true
}

type Key<'a> = (bool, &'a str);
type Origins = BTreeMap<String, String>;
#[derive(Default)]
struct Cost<'a> {
    bytes: usize,
    slots: usize,
    refs: Vec<Key<'a>>,
    variables: Vec<&'a str>,
}
impl<'a> Cost<'a> {
    fn add(&mut self, p: &Pattern<&'a str>) {
        for e in &p.elements {
            match e {
                PatternElement::TextElement { value } => self.bytes += value.len(),
                PatternElement::Placeable { expression } => {
                    self.slots += 1;
                    self.bytes += 6;
                    match expression {
                        Expression::Select { selector, variants } => {
                            if let InlineExpression::VariableReference { id } = selector {
                                self.variables.push(id.name);
                            }
                            for v in variants {
                                self.add(&v.value)
                            }
                        }
                        Expression::Inline(InlineExpression::MessageReference { id, .. }) => {
                            self.refs.push((false, id.name))
                        }
                        Expression::Inline(InlineExpression::TermReference { id, .. }) => {
                            self.refs.push((true, id.name))
                        }
                        Expression::Inline(InlineExpression::VariableReference { id }) => {
                            self.variables.push(id.name);
                            self.bytes += 12;
                        }
                        _ => self.bytes += 12,
                    }
                }
            }
        }
    }
}
// Bound the entire reference graph before Fluent allocates any expanded text.
fn estimate<'a>(
    k: Key<'a>,
    graph: &BTreeMap<Key<'a>, Cost<'a>>,
    memo: &mut BTreeMap<Key<'a>, Option<(usize, usize)>>,
    depth: usize,
) -> Option<(usize, usize)> {
    if depth > 16 {
        return None;
    }
    if let Some(v) = memo.get(&k) {
        return *v;
    }
    let Some(c) = graph.get(&k) else {
        return Some((0, 0));
    };
    memo.insert(k, None);
    let (mut bytes, mut slots) = (c.bytes, c.slots);
    for &r in &c.refs {
        let (b, n) = estimate(r, graph, memo, depth + 1)?;
        bytes += b;
        slots += n;
        if bytes > 4096 || slots > 16 {
            return None;
        }
    }
    let value = (bytes <= 4096 && slots <= 16).then_some((bytes, slots));
    memo.insert(k, value);
    value
}
type Schema<'a> = BTreeMap<&'a str, Vec<&'a str>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum FilterIssue {
    Invalid,
    Duplicate,
    Unknown,
    Arguments,
}

// The application and theme paths still drop individual entries. Plugin data
// is a build input: fail the whole language instead of silently dropping it.
fn filter_files<'a>(
    sources: impl Iterator<Item = (&'a str, &'a str)>,
    theme: bool,
    parent: &'a str,
    d: &mut Vec<Diagnostic>,
) -> (FluentResource, Origins) {
    let (resource, files, _) = filter_by_schema(
        sources,
        theme,
        parent,
        Some(&SCHEMA),
        false,
        |file, id, _, _| {
            if d.len() < 100 {
                d.push(
                    Diagnostic::new(DiagKind::FtlEntryDropped)
                        .arg("file", file)
                        .arg("id", id),
                )
            }
        },
    );
    (resource, files)
}

type FilterError<'a> = (&'a str, std::ops::Range<usize>, FilterIssue);

/// No schema means derive English parameters from this plugin's own graph.
/// The result borrows only from bounded, validated sources, never from SCHEMA.
pub(crate) fn filter_plugin<'a>(
    sources: &[(&'a str, &'a str)],
    english: Option<&Schema<'_>>,
) -> Result<(FluentResource, Schema<'a>), FilterError<'a>> {
    let mut error = None;
    let (resource, _, schema) = filter_by_schema(
        sources.iter().copied(),
        false,
        "",
        english,
        true,
        |file, _, range, kind| {
            error.get_or_insert((file, range, kind));
        },
    );
    match error {
        Some(e) => Err(e),
        None => Ok((resource, schema)),
    }
}

// Only called after estimate: at most sixteen expanded placeables.
fn parameters<'a>(k: Key<'a>, graph: &BTreeMap<Key<'a>, Cost<'a>>, args: &mut Vec<&'a str>) {
    if let Some(c) = graph.get(&k) {
        args.extend_from_slice(&c.variables);
        for &r in &c.refs {
            parameters(r, graph, args);
        }
    }
}

fn filter_by_schema<'a>(
    sources: impl Iterator<Item = (&'a str, &'a str)>,
    theme: bool,
    parent: &'a str,
    schema: Option<&Schema<'_>>,
    plugin: bool,
    mut report: impl FnMut(&'a str, &str, std::ops::Range<usize>, FilterIssue),
) -> (FluentResource, Origins, Schema<'a>) {
    use FilterIssue::*;
    let mut entries = BTreeMap::new();
    for (file, src) in sources.chain(std::iter::once(("", parent))) {
        if !file.is_empty() && !bounded(src) {
            report(file, "*", 0..0, Invalid);
            continue;
        }
        let parsed = fluent_syntax::parser::parse(src).unwrap_or_else(|(a, errors)| {
            if plugin && let Some(e) = errors.first() {
                report(file, "*", e.pos.clone(), Invalid);
            }
            a
        });
        for e in parsed.body {
            let key = match &e {
                Entry::Message(m) => (false, m.id.name),
                Entry::Term(t) => (true, t.id.name),
                Entry::Junk { .. } => {
                    report(file, "*", 0..0, Invalid);
                    continue;
                }
                _ => continue,
            };
            // The parser borrows verbatim identifiers from this source.
            let at = key.1.as_ptr() as usize - src.as_ptr() as usize;
            let range = at..at + key.1.len();
            if entries.contains_key(&key) {
                if !file.is_empty() {
                    report(file, key.1, range, Duplicate)
                }
                continue;
            }
            entries.insert(key, (file, range, e));
        }
    }
    let names = entries.keys().copied().collect();
    let mut graph = BTreeMap::new();
    for (&k, (_, _, e)) in &entries {
        let p = match e {
            Entry::Message(m) if m.attributes.is_empty() => m.value.as_ref(),
            Entry::Term(t) if !theme && t.attributes.is_empty() => Some(&t.value),
            _ => None,
        };
        // For plugins validate the effective (including referenced) parameters
        // below, not just variables directly present in this pattern.
        let allowed = if plugin {
            None
        } else if k.0 {
            Some(&[][..])
        } else {
            Some(
                schema
                    .and_then(|s| s.get(k.1))
                    .map(Vec::as_slice)
                    .unwrap_or_default(),
            )
        };
        if let Some(p) = p
            && valid(p, theme, allowed, &names)
        {
            let mut c = Cost::default();
            c.add(p);
            graph.insert(k, c);
        }
    }
    let mut memo = BTreeMap::new();
    let mut ast = Resource { body: vec![] };
    let mut origins = Origins::new();
    let mut parameters_by_id = Schema::new();
    for (k, (file, range, e)) in entries {
        if !graph.contains_key(&k) || estimate(k, &graph, &mut memo, 0).is_none() {
            report(file, k.1, range, Invalid);
            continue;
        }
        if plugin {
            let mut args = Vec::new();
            parameters(k, &graph, &mut args);
            args.sort_unstable();
            args.dedup();
            if k.0 {
                if !args.is_empty() {
                    report(file, k.1, range, Invalid);
                    continue;
                }
            } else {
                if let Some(schema) = schema {
                    let Some(allowed) = schema.get(k.1) else {
                        report(file, k.1, range, Unknown);
                        continue;
                    };
                    if args.iter().any(|arg| !allowed.contains(arg)) {
                        report(file, k.1, range, Arguments);
                        continue;
                    }
                }
                parameters_by_id.insert(k.1, args);
            }
        } else if !file.is_empty() && !k.0 {
            origins.insert(k.1.into(), file.into());
        }
        ast.body.push(e);
    }
    let resource = FluentResource::try_new(fluent_syntax::serializer::serialize(&ast))
        .unwrap_or_else(|(r, _)| {
            report("", "*", 0..0, Invalid);
            r
        });
    (resource, origins, parameters_by_id)
}
static SCHEMA: std::sync::LazyLock<Schema<'static>> =
    std::sync::LazyLock::new(|| schema(include_str!("en.ftl")));
pub(super) fn schema(text: &'static str) -> Schema<'static> {
    fn collect(p: &Pattern<&'static str>, args: &mut Vec<&'static str>) {
        for element in &p.elements {
            if let PatternElement::Placeable { expression } = element {
                let selector = match expression {
                    Expression::Inline(i) => i,
                    Expression::Select { selector, variants } => {
                        for v in variants {
                            collect(&v.value, args)
                        }
                        selector
                    }
                };
                match selector {
                    InlineExpression::VariableReference { id } => args.push(id.name),
                    _ => panic!(),
                }
            }
        }
    }
    let ast = fluent_syntax::parser::parse(text).unwrap();
    let mut result = Schema::new();
    for entry in ast.body {
        if let Entry::Message(m) = entry {
            let mut args = vec![];
            collect(m.value.as_ref().unwrap(), &mut args);
            for attr in m.attributes {
                collect(&attr.value, &mut args)
            }
            args.sort();
            args.dedup();
            assert!(result.insert(m.id.name, args).is_none());
        }
    }
    result
}
