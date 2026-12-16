use crate::theme::Diagnostic;
use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use std::time::Duration;
use unic_langid::LanguageIdentifier as Tag;
mod pseudo;
pub enum Arg {
    N(f64),
    S(String),
}
mod packs;
pub use packs::PackSet;
pub(crate) use packs::{FilterIssue, filter_plugin};
pub fn chain_for(selected: &str, os: &[String], available: &[Tag]) -> Vec<Tag> {
    let mut chain = vec![];
    for raw in std::iter::once(selected).chain(os.iter().map(String::as_str)) {
        if let Ok(mut tag) = raw.replace('_', "-").parse::<Tag>() {
            loop {
                if available.contains(&tag) && !chain.contains(&tag) {
                    chain.push(tag.clone())
                }
                if tag.variants().len() > 0 {
                    tag.clear_variants()
                } else if tag.region.take().is_none() && tag.script.take().is_none() {
                    break;
                }
            }
            if !chain.is_empty() {
                break;
            }
        }
    }
    let en = "en".parse().unwrap();
    if !chain.contains(&en) {
        chain.push(en)
    }
    chain
}
type Bundle = FluentBundle<std::sync::Arc<FluentResource>>;
pub struct Localiser {
    origins: Vec<std::collections::BTreeMap<String, String>>,
    remaining: Vec<std::cell::Cell<usize>>,
    failed: std::cell::RefCell<std::collections::HashSet<(usize, String)>>,
    runtime: std::cell::RefCell<std::collections::BTreeMap<(String, String), Diagnostic>>,
    pub choices: Vec<(String, Option<String>)>,
    pub warnings: Vec<Diagnostic>,
    langs: Vec<(Tag, Bundle)>,
    decimal: char,
    group: char,
}
impl Localiser {
    pub fn new(selected: &str, os: &[String], packs: &PackSet) -> Self {
        #[cfg(test)]
        if selected == "en-XA" {
            return Self::pseudo(packs);
        }
        packs.build(selected, os)
    }

    /// Opt-in developer locale. Normal OS and user language lookup must
    /// never turn on pseudo-localisation implicitly.
    pub fn pseudo(packs: &PackSet) -> Self {
        let mut l = packs.build("en", &[]);
        l.langs[0].0 = "en-XA".parse().unwrap();
        l
    }
    pub fn tag(&self) -> &Tag {
        &self.langs[0].0
    }
    /// Includes installed parents, in exactly the same order as app lookup.
    pub fn chain(&self) -> Vec<Tag> {
        let mut chain: Vec<_> = self.langs.iter().map(|(tag, _)| tag.clone()).collect();
        // en-XA uses the English bundle and changes its display tag.
        let en = "en".parse::<Tag>().unwrap();
        if !chain.contains(&en) {
            chain.push(en);
        }
        chain
    }

    pub(crate) fn plugin_text(&self, text: String) -> String {
        if self.tag().to_string() == "en-XA" {
            return pseudo::pseudo(&text);
        }
        text
    }

    pub fn runtime_warnings(&self) -> Vec<Diagnostic> {
        self.runtime.borrow().values().cloned().collect()
    }

    fn record(&self, index: usize, id: &str) {
        let file = self.origins[index]
            .get(id)
            .cloned()
            .unwrap_or_else(|| self.langs[index].0.to_string());
        let mut map = self.runtime.borrow_mut();
        let remaining = &self.remaining[index];
        if remaining.get() > 0 {
            map.entry((file.clone(), id.into())).or_insert_with(|| {
                remaining.set(remaining.get() - 1);
                Diagnostic::new(crate::theme::DiagKind::FtlFormat)
                    .arg("id", id)
                    .arg("file", file)
            });
        }
    }
    fn lookup(&self, id: &str, args: &[(&str, Arg)]) -> Option<String> {
        let mut a = FluentArgs::new();
        for (k, v) in args {
            match v {
                Arg::N(n) => a.set(*k, *n),
                Arg::S(s) => a.set(*k, s.as_str()),
            }
        }
        self.langs
            .iter()
            .enumerate()
            .find_map(|(index, (_tag, b))| {
                if !self.origins[index].contains_key(id) {
                    return None;
                }
                let key = (index, id.to_owned());
                if self.failed.borrow().contains(&key) {
                    return None;
                }
                let mut errors = vec![];
                let s = b.format_pattern(b.get_message(id)?.value()?, Some(&a), &mut errors);
                if errors.is_empty() && s.len() <= 4096 {
                    if _tag.to_string() == "en-XA" {
                        return Some(pseudo::pseudo(&s));
                    }
                    Some(s.into_owned())
                } else {
                    self.failed.borrow_mut().insert(key);
                    self.record(index, id);
                    None
                }
            })
    }
    pub fn t(&self, id: &str, args: &[(&str, Arg)]) -> String {
        self.lookup(id, args).unwrap_or_else(|| {
            if !self.langs.iter().any(|(_, b)| b.has_message(id)) {
                self.record(0, id)
            }
            id.into()
        })
    }
    pub fn diag(&self, d: &Diagnostic) -> String {
        let mut s = self.t(
            d.kind.id(),
            &d.args
                .iter()
                .map(|(k, v)| (*k, Arg::S(v.clone())))
                .collect::<Vec<_>>(),
        );
        if let Some(detail) = &d.detail {
            s.push_str(": ");
            s.push_str(detail)
        }
        s
    }
    pub fn number(&self, id: &str, v: f64, d: u8) -> String {
        self.t(id, &[("value", Arg::S(self.n(v, d)))])
    }
    pub fn n(&self, v: f64, decimals: u8) -> String {
        let scale = 10f64.powi(decimals.into());
        let x = (v * scale).round() / scale;
        let s = format!("{:.*}", decimals as usize, x.abs());
        let (whole, frac) = s.split_once('.').unwrap_or((&s, ""));
        let mut out = String::new();
        if x < 0. {
            out.push('-')
        }
        for (i, c) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i) % 3 == 0 {
                out.push(self.group)
            }
            out.push(c)
        }
        if !frac.is_empty() {
            out.push(self.decimal);
            out.push_str(frac)
        }
        out
    }
    fn time(&self, d: Duration, prefix: &str) -> String {
        let m = d.as_secs() / 60;
        if m == 0 {
            return self.t(&format!("{prefix}-short"), &[]);
        }
        let mut parts = vec![];
        for (unit, n) in [
            ("days", m / 1440),
            ("hours", m / 60 % 24),
            ("minutes", m % 60),
        ] {
            if n != 0 {
                parts.push(self.t(
                    &format!("{prefix}-{unit}"),
                    &[
                        ("n", Arg::N(n as f64)),
                        ("display", Arg::S(self.n(n as f64, 0))),
                    ],
                ));
                if prefix != "duration" || parts.len() == 2 {
                    break;
                }
            }
        }
        parts.join(" ")
    }
    pub fn duration(&self, d: Duration) -> String {
        self.time(d, "duration")
    }
    pub fn ago(&self, d: Duration) -> String {
        self.time(d, "ago")
    }
    pub fn until(&self, d: Duration) -> String {
        self.time(d, "until")
    }
}

pub(crate) use packs::tag as theme_tag;
pub(crate) fn theme_resource(src: &str) -> (FluentResource, bool) {
    packs::filter(src, true)
}
pub struct Labels<'a>(
    Vec<(
        Vec<Bundle>,
        &'a Bundle,
        &'a std::collections::BTreeMap<String, String>,
    )>,
);
impl Localiser {
    pub fn with_theme(&self, assets: &crate::theme::Assets) -> Labels<'_> {
        Labels(
            self.langs
                .iter()
                .zip(&self.origins)
                .map(|((tag, app), files)| {
                    let layers = assets
                        .translations
                        .iter()
                        .rev()
                        .filter(|(k, _)| k.eq_ignore_ascii_case(&tag.to_string()))
                        .map(|(_, src)| {
                            let mut b = Bundle::new(vec![tag.clone()]);
                            let _ = b.add_resource(src.clone());
                            b
                        })
                        .collect();
                    (layers, app, files)
                })
                .collect(),
        )
    }
}
impl Labels<'_> {
    pub fn label(&self, id: Option<&str>, literal: &str) -> String {
        if let Some(id) = id {
            for (layers, app, files) in &self.0 {
                for b in layers.iter().chain(files.contains_key(id).then_some(*app)) {
                    if let Some(p) = b.get_message(id).and_then(|m| m.value()) {
                        let mut errors = vec![];
                        let value = b.format_pattern(p, None, &mut errors);
                        if errors.is_empty() && value.len() <= 4096 {
                            return value.into_owned();
                        }
                    }
                }
            }
        }
        literal.into()
    }
}

#[cfg(test)]
mod tests;
