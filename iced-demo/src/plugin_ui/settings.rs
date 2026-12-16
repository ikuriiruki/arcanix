use super::{FieldDecl, FieldKind, limits::*};
use crate::theme::DiagKind;
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{self, Write},
    sync::Arc,
};

#[derive(Clone, Debug, Default)]
pub struct Settings {
    defaults: Arc<Defaults>,
    overrides: Map<String, Value>,
    present: BTreeSet<String>,
}

#[derive(Debug, Default)]
struct Defaults {
    public: BTreeMap<String, (Value, usize)>,
    // Sum of encoded key/value pairs, counting the colon and comma for each.
    bytes: usize,
}

impl Settings {
    /// Borrow effective public values without materializing a map. Secret
    /// presence is kept separate and available only through `has`.
    pub fn iter_public(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.overrides
            .iter()
            .map(|(key, value)| (key.as_str(), value))
            .chain(self.defaults.public.iter().filter_map(|(key, (value, _))| {
                (!self.overrides.contains_key(key)).then_some((key.as_str(), value))
            }))
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.overrides
            .get(key)
            .or_else(|| self.defaults.public.get(key).map(|(v, _)| v))
    }

    pub fn has(&self, key: &str) -> bool {
        self.present.contains(key) || self.get(key).is_some()
    }

    pub fn validate(
        fields: &[FieldDecl],
        input: Map<String, Value>,
        secret_presence: BTreeMap<String, bool>,
    ) -> Result<Self, DiagKind> {
        let schema = SettingsSchema::new(fields)?;
        let mut settings = schema.builder();
        for (key, value) in input {
            settings.insert(schema.public_field(&key)?, key, value)?;
        }
        for (key, present) in secret_presence {
            settings.presence(&schema, key, present)?;
        }
        settings.finish()
    }
}

/// One schema and one default map per package. Fixtures own only their
/// explicit overrides and secret presence flags.
pub(super) struct SettingsSchema<'a> {
    fields: BTreeMap<&'a str, &'a FieldDecl>,
    defaults: Arc<Defaults>,
}

impl<'a> SettingsSchema<'a> {
    pub(super) fn new(fields: &'a [FieldDecl]) -> Result<Self, DiagKind> {
        let mut declarations = BTreeMap::new();
        let mut defaults = Defaults::default();
        for field in fields {
            if declarations.insert(field.key.as_str(), field).is_some() {
                return Err(DiagKind::UiField);
            }
            if let Some(value) = &field.default {
                if field.kind == FieldKind::Secret {
                    return Err(DiagKind::UiSecret);
                }
                if !field.kind.accepts(value) {
                    return Err(DiagKind::UiField);
                }
                let bytes = field_bytes(&field.key, value)?;
                defaults.bytes = add_bytes(defaults.bytes, bytes)?;
                if defaults.public.len() >= DATA_KEYS {
                    return Err(DiagKind::UiLimit);
                }
                defaults
                    .public
                    .insert(field.key.clone(), (value.clone(), bytes));
            }
        }
        Ok(Self {
            fields: declarations,
            defaults: Arc::new(defaults),
        })
    }

    pub(super) fn builder(&self) -> SettingsBuilder {
        SettingsBuilder {
            result: Settings {
                defaults: Arc::clone(&self.defaults),
                overrides: Map::new(),
                present: BTreeSet::new(),
            },
            bytes: self.defaults.bytes,
            count: self.defaults.public.len(),
        }
    }

    pub(super) fn public_field(&self, key: &str) -> Result<&FieldDecl, DiagKind> {
        match self.fields.get(key) {
            Some(f) if f.kind == FieldKind::Secret => Err(DiagKind::UiSecret),
            Some(f) => Ok(f),
            None => Err(DiagKind::UiSettings),
        }
    }
}

pub(super) struct SettingsBuilder {
    result: Settings,
    bytes: usize,
    count: usize,
}

impl SettingsBuilder {
    // All callers supply unique keys from a map.
    pub(super) fn insert(
        &mut self,
        field: &FieldDecl,
        key: String,
        value: Value,
    ) -> Result<(), DiagKind> {
        if !field.kind.accepts(&value) {
            return Err(DiagKind::UiSettings);
        }
        if let Some((_, default_bytes)) = self.result.defaults.public.get(&key) {
            self.bytes = self
                .bytes
                .checked_sub(*default_bytes)
                .ok_or(DiagKind::UiLimit)?;
        } else {
            self.count = self
                .count
                .checked_add(1)
                .filter(|n| *n <= DATA_KEYS)
                .ok_or(DiagKind::UiLimit)?;
        }
        self.bytes = self
            .bytes
            .checked_add(field_bytes(&key, &value)?)
            .ok_or(DiagKind::UiLimit)?;
        self.result.overrides.insert(key, value);
        Ok(())
    }

    pub(super) fn presence(
        &mut self,
        schema: &SettingsSchema<'_>,
        key: String,
        present: bool,
    ) -> Result<(), DiagKind> {
        if !schema
            .fields
            .get(key.as_str())
            .is_some_and(|f| f.kind == FieldKind::Secret)
        {
            return Err(DiagKind::UiSettings);
        }
        if present {
            self.result.present.insert(key);
        }
        Ok(())
    }

    pub(super) fn finish(self) -> Result<Settings, DiagKind> {
        add_bytes(self.bytes, 0)?;
        Ok(self.result)
    }
}

fn add_bytes(current: usize, add: usize) -> Result<usize, DiagKind> {
    // A closing brace replaces the final comma; add one byte for the opening brace.
    current
        .checked_add(add)
        .filter(|&n| n < DATA_TOTAL)
        .ok_or(DiagKind::UiLimit)
}

fn field_bytes(key: &str, value: &Value) -> Result<usize, DiagKind> {
    if key.len() > DATA_STRING {
        return Err(DiagKind::UiLimit);
    }
    let mut budget = BytesLeft(DATA_TOTAL - 2);
    serde_json::to_writer(&mut budget, key).map_err(|_| DiagKind::UiLimit)?;
    serde_json::to_writer(&mut budget, value).map_err(|_| DiagKind::UiLimit)?;
    Ok(DATA_TOTAL - budget.0)
}

/// Count the actual JSON encoding, including escapes, without a second buffer.
pub(super) struct BytesLeft(pub(super) usize);
impl Write for BytesLeft {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        self.0 = self
            .0
            .checked_sub(data.len())
            .ok_or(io::ErrorKind::FileTooLarge)?;
        Ok(data.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
