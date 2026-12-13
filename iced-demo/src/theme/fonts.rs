use super::*;
#[derive(Clone, Debug, Default)]
pub struct ThemeFonts {
    pub bytes: Vec<Vec<u8>>,
    pub families: BTreeMap<String, &'static str>,
    pub errors: Vec<Diagnostic>,
}
static N: OnceLock<std::sync::Mutex<Vec<&'static str>>> = OnceLock::new();
pub(super) fn lookup(s: &str) -> Option<&'static str> {
    N.get()?.lock().ok()?.iter().copied().find(|x| *x == s)
}
pub(super) fn intern(s: &str) -> Option<&'static str> {
    let mut n = N.get_or_init(Default::default).lock().ok()?;
    if let Some(v) = n.iter().find(|v| **v == s) {
        return Some(*v);
    }
    if n.len() >= 64 {
        return None;
    }
    let v = Box::leak(s.to_owned().into_boxed_str());
    n.push(v);
    Some(v)
}
pub fn load_fonts(a: &Assets, b: &mut Budget) -> ThemeFonts {
    let mut out = ThemeFonts::default();
    let roles = ["display", "title", "strong", "body", "caption"];
    for (k, v) in &a.fonts {
        let r = (|| -> Result<_, Diagnostic> {
            if k != "*" && !roles.contains(&k.as_str()) {
                return Err(Diagnostic::new(DiagKind::FontRole).arg("k", &k));
            }
            let data = read_bounded(&v.folder, &v.value, FONT_LIMIT, b)?;
            let face = ttf_parser::Face::parse(&data, 0)
                .map_err(|e| Diagnostic::new(DiagKind::FontUnreadable).detail(e))?;
            let name = [16, 1]
                .into_iter()
                .find_map(|id| {
                    face.names()
                        .into_iter()
                        .filter(|n| n.name_id == id)
                        .find_map(|n| n.to_string())
                })
                .filter(|s| !s.is_empty() && s.len() <= 64)
                .ok_or(Diagnostic::new(DiagKind::FontName))?;
            let name = intern(&name).ok_or(Diagnostic::new(DiagKind::FontLimit))?;
            out.bytes.push(data);
            for role in roles {
                if k == "*" || k == role {
                    out.families.insert(role.into(), name);
                }
            }
            Ok(())
        })();
        if let Err(e) = r {
            out.errors.push(e.context(&v.value))
        }
    }
    out
}
