use crate::theme::*;
use std::path::{Path, PathBuf};
pub fn config_root() -> Option<PathBuf> {
    let env = |k| std::env::var_os(k).map(PathBuf::from);
    if let Some(root) = env("ARCANIX_CONFIG_DIR") {
        return Some(root);
    }
    if cfg!(windows) {
        Some(env("APPDATA")?.join("Arcanix"))
    } else {
        Some(
            env("XDG_CONFIG_HOME")
                .or_else(|| env("HOME").map(|p| p.join(".config")))?
                .join("arcanix"),
        )
    }
}

pub fn load_at(root: &Path) -> String {
    std::fs::read(root.join("settings.json"))
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.get("language")?.as_str().map(String::from))
        .unwrap_or_else(|| "system".into())
}
pub fn load_language() -> String {
    config_root().map_or_else(|| "system".into(), |p| load_at(&p))
}
pub fn save_language(tag: &str) -> Result<(), Diagnostic> {
    save_at(
        &config_root().ok_or_else(|| Diagnostic::new(DiagKind::Settings).detail("config"))?,
        tag,
    )
}
pub fn save_at(root: &Path, tag: &str) -> Result<(), Diagnostic> {
    fn write(root: &Path, tag: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(root)?;
        let path = root.join("settings.json");
        let mut obj: serde_json::Map<String, serde_json::Value> = match std::fs::read(&path) {
            Ok(b) => serde_json::from_slice(&b)?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Default::default(),
            Err(e) => return Err(e),
        };
        obj.insert("language".into(), tag.into());
        let tmp = tempfile::NamedTempFile::new_in(root)?;
        serde_json::to_writer(&tmp, &obj)?;
        tmp.persist(path)?;
        Ok(())
    }
    write(root, tag).map_err(|e| Diagnostic::new(DiagKind::Settings).detail(e))
}
