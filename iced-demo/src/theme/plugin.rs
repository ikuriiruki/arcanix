//! Fixed, read-only template inputs. Package variant tokens are output,
//! not overrides for these shell-owned values.
use super::{ArcanixTheme, BUILTIN, Library, ThemeSettings, Tokens, resolve};
use serde_json::{Map, Value};
use std::sync::OnceLock;

fn plugin_values(tokens: &Tokens, settings: &ThemeSettings) -> Value {
    let mut root = Map::new();
    let mode = stringify!(mode);
    let accent = stringify!(accent);
    root.insert(mode.into(), tokens.values[mode].clone());
    root.insert(accent.into(), settings[accent].clone());
    let mut levels = Map::new();
    for key in [
        stringify!(ok),
        stringify!(warn),
        stringify!(critical),
        stringify!(neutral),
    ] {
        let color = &tokens.colors[&format!("level.{key}")]; // i18n-ignore: DS level token
        let [r, g, b, a] = color.into_rgba8();
        let value = format!("#{r:02X}{g:02X}{b:02X}{a:02X}"); // i18n-ignore: hexadecimal RGBA
        levels.insert(key.into(), value.into());
    }
    root.insert(stringify!(levels).into(), Value::Object(levels));
    Value::Object(root)
}

impl ArcanixTheme {
    /// The semantic "theme" root only, with no widget, resource, profile or
    /// settings bundle. Safe to pass to the template worker as a value.
    pub fn plugin_values(&self) -> Value {
        plugin_values(&self.tokens, &self.settings)
    }
}

/// Same defaults as the preview, without constructing a renderer or any
/// widgets. Resolve both built-ins once per process; never scan user themes.
pub(crate) fn builtin_plugin_values() -> &'static [Value; BUILTIN.len()] {
    static VALUES: OnceLock<[Value; BUILTIN.len()]> = OnceLock::new();
    VALUES.get_or_init(|| {
        let library = Library::scan(&[]).0;
        BUILTIN.map(|id| {
            let loaded = library.load(id);
            assert!(loaded.errors.is_empty(), "{:?}", loaded.errors);
            let (tokens, settings) = resolve(&loaded.file, &ThemeSettings::new(), true).unwrap();
            plugin_values(&tokens, &settings)
        })
    })
}
