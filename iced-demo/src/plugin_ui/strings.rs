//! A plugin owns a completely separate Fluent scope. Rendering keeps ids and
//! values; only the UI formats them against its current Localiser.
use super::{Report, limits};
use crate::{
    i18n::{Arg, FilterIssue, Localiser, filter_plugin},
    theme::DiagKind::*,
};
use fluent_bundle::{FluentArgs, FluentResource, concurrent::FluentBundle};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use unic_langid::LanguageIdentifier as Tag;

const LANGUAGES: &str = "languages"; // i18n-ignore: package folder
const EN: &str = "en"; // i18n-ignore: required source language
const MAX_LANGUAGE: usize = 4 << 20;
pub(super) const MAX_FILES: usize = 64;

/// No application resources or Localiser stored here. The private thread-safe
/// bundles are never sent in a View or exposed to expression evaluation.
#[derive(Default)]
pub struct PluginStrings {
    bundles: BTreeMap<Tag, FluentBundle<FluentResource>>,
    schema: BTreeMap<String, Vec<Arc<str>>>,
}

impl PluginStrings {
    pub(super) fn load(files: &BTreeMap<String, Vec<u8>>) -> Result<Self, Report> {
        let mut sources = BTreeMap::<&str, Vec<(&str, &str)>>::new();
        for (file, bytes) in files {
            let Some((tag, _)) = file
                .strip_prefix(LANGUAGES)
                .and_then(|rest| rest.strip_prefix('/'))
                .and_then(|rest| rest.split_once('/'))
            else {
                continue;
            };
            let text = std::str::from_utf8(bytes).map_err(|_| Report::new(UiFluent, file))?;
            sources.entry(tag).or_default().push((file, text));
        }
        let english = sources
            .remove(EN)
            .ok_or_else(|| Report::new(UiEnglishRequired, LANGUAGES))?;
        let mut result = Self::default();
        let mut schema = None;
        for (raw, files) in std::iter::once((EN, english)).chain(sources) {
            let file = files[0].0;
            let tag = raw
                .parse::<Tag>()
                .map_err(|_| Report::new(UiFluent, file))?;
            if files.len() > MAX_FILES
                || files
                    .iter()
                    .try_fold(MAX_LANGUAGE, |left, (_, s)| left.checked_sub(s.len()))
                    .is_none()
            {
                return Err(Report::new(UiLimit, file));
            }
            let (resource, params) =
                filter_plugin(&files, schema.as_ref()).map_err(|(origin, range, issue)| {
                    let kind = match issue {
                        FilterIssue::Invalid => UiFluent,
                        FilterIssue::Duplicate => UiFluentDuplicate,
                        FilterIssue::Unknown => UiMissingFluentId,
                        FilterIssue::Arguments => UiFluentArgs,
                    };
                    if let Some((_, s)) = files.iter().find(|(f, _)| *f == origin) {
                        Report::at(kind, origin, s, range)
                    } else {
                        Report::new(kind, file)
                    }
                })?;
            let mut bundle = FluentBundle::new_concurrent(vec![tag.clone()]);
            bundle
                .add_resource(resource)
                .map_err(|_| Report::new(UiFluent, file))?;
            result.bundles.insert(tag, bundle);
            if raw == EN {
                schema = Some(params);
            }
        }
        // References may share a long parameter name across thousands of ids.
        let mut names = BTreeSet::<Arc<str>>::new();
        for (id, args) in schema.unwrap_or_default() {
            let args = args
                .into_iter()
                .map(|arg| {
                    if let Some(name) = names.get(arg) {
                        return name.clone();
                    }
                    let name = Arc::<str>::from(arg);
                    names.insert(name.clone());
                    name
                })
                .collect();
            result.schema.insert(id.into(), args);
        }
        Ok(result)
    }

    pub fn has(&self, id: &str) -> bool {
        self.schema.contains_key(id)
    }

    pub(super) fn check_args(
        &self,
        id: &str,
        names: &BTreeSet<&str>,
    ) -> Result<(), crate::theme::DiagKind> {
        let required = self.schema.get(id).ok_or(UiMissingFluentId)?;
        if names.len() != required.len() || required.iter().any(|k| !names.contains(k.as_ref())) {
            return Err(UiFluentArgs);
        }
        Ok(())
    }

    pub fn t(&self, l: &Localiser, id: &str, args: &[(&str, Arg)]) -> String {
        let mut values = FluentArgs::new();
        for (k, v) in args {
            match v {
                Arg::N(n) if n.is_finite() => values.set(*k, *n),
                Arg::S(s) if s.len() <= limits::DATA_STRING => values.set(*k, s.as_str()),
                _ => return id.to_owned(),
            }
        }
        for tag in l.chain() {
            let Some(bundle) = self.bundles.get(&tag) else {
                continue;
            };
            let Some(pattern) = bundle.get_message(id).and_then(|m| m.value()) else {
                continue;
            };
            let mut errors = vec![];
            let value = bundle.format_pattern(pattern, Some(&values), &mut errors);
            if errors.is_empty() && value.len() <= limits::DATA_STRING {
                return l.plugin_text(value.into_owned());
            }
        }
        id.to_owned()
    }
}
