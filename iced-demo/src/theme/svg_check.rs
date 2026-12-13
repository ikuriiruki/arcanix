use super::Icon;
use super::{DiagKind, Diagnostic};
impl Icon {
    pub fn name(self) -> &'static str {
        static N: std::sync::OnceLock<[String; Icon::ALL.len()]> = std::sync::OnceLock::new();
        &N.get_or_init(|| {
            Icon::ALL.map(|i| {
                let mut s = String::new();
                for c in format!("{i:?}").chars() {
                    if !s.is_empty() && c.is_uppercase() {
                        s.push('-')
                    }
                    s.push(c.to_ascii_lowercase())
                }
                s
            })
        })[self as usize]
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|i| i.name() == s)
    }
}
pub fn safe_svg(bytes: &[u8]) -> Result<(), Diagnostic> {
    let s =
        std::str::from_utf8(bytes).map_err(|e| Diagnostic::new(DiagKind::SvgRejected).detail(e))?;
    if s.contains("<!DOCTYPE") || s.contains("<!ENTITY") {
        return Err(Diagnostic::new(DiagKind::SvgDtd));
    }
    let doc = roxmltree::Document::parse(s)
        .map_err(|e| Diagnostic::new(DiagKind::SvgRejected).detail(e))?;
    if doc.root_element().tag_name().name() != "svg" {
        return Err(Diagnostic::new(DiagKind::SvgExpected));
    }
    let fragment = |v: &str| {
        v.starts_with('#')
            && v.len() > 1
            && v[1..]
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
    };
    for n in doc.descendants().filter(|n| n.is_element()) {
        let tag = n.tag_name();
        if tag.namespace()!=Some("http://www.w3.org/2000/svg")||!"svg g path circle ellipse line polyline polygon rect defs title desc linearGradient radialGradient stop clipPath mask".split_whitespace().any(|k|k==tag.name()){return Err(Diagnostic::new(DiagKind::SvgElement).arg("first", &tag.name()))}
        for a in n.attributes() {
            let v = a.value();
            let ok = if a.name() == "href" {
                matches!(a.namespace(), None | Some("http://www.w3.org/1999/xlink")) && fragment(v)
            } else {
                a.namespace().is_none()&&"d x y x1 y1 x2 y2 cx cy r rx ry width height viewBox fill stroke stroke-width stroke-linecap stroke-linejoin stroke-opacity fill-opacity opacity transform points offset stop-color stop-opacity id class clip-path mask gradientUnits gradientTransform".split_whitespace().any(|k|k==a.name())&&(!v.to_ascii_lowercase().contains("url")||v.strip_prefix("url(").and_then(|s|s.strip_suffix(')')).is_some_and(fragment))
            };
            if !ok {
                return Err(Diagnostic::new(DiagKind::SvgAttribute).arg("first", &a.name()));
            }
        }
    }
    Ok(())
}
