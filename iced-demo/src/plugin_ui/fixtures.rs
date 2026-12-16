//! Fixtures supply data and inert action signatures, never plugin invokers.
use super::{
    Report, Settings,
    limits::*,
    settings::{BytesLeft, SettingsSchema},
};
use crate::theme::DiagKind;
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, value::RawValue};
use std::{
    collections::BTreeMap,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Debug)]
pub enum Snapshot {
    Loading,
    Ready(Value),
    Stale(Value),
    Error,
}

#[derive(Clone, Debug)]
pub struct Fixture {
    pub snapshot: Snapshot,
    pub settings: Settings,
    pub clock: SystemTime,
    pub locale: Option<String>,
    pub tokens: Value,
    pub actions: ActionTable,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ArgType {
    String,
    #[serde(alias = "boolean")]
    Bool,
    #[serde(alias = "integer")]
    Int,
    Number,
    Null,
    Array,
    Object,
}

impl ArgType {
    pub fn accepts(self, v: &Value) -> bool {
        match self {
            Self::String => v.is_string(),
            Self::Bool => v.is_boolean(),
            Self::Int => v.is_i64(),
            Self::Number => v.is_number(),
            Self::Null => v.is_null(),
            Self::Array => v.is_array(),
            Self::Object => v.is_object(),
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ActionTable(BTreeMap<String, Vec<ArgType>>);

impl ActionTable {
    pub fn get(&self, id: &str) -> Option<&[ArgType]> {
        self.0.get(id).map(Vec::as_slice)
    }

    pub fn accepts(&self, id: &str, values: &[Value]) -> bool {
        self.get(id).is_some_and(|schema| {
            schema.len() == values.len() && schema.iter().zip(values).all(|(t, v)| t.accepts(v))
        })
    }
}

pub fn valid_action_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Action<'a> {
    #[serde(borrow)]
    id: &'a RawValue,
    #[serde(borrow)]
    args: &'a RawValue,
}

// Borrow the exact source slices. Semantic diagnostics can refer to a field or
// value without storing the source, inspecting parser messages, or reopening it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields, default)]
struct Input<'a> {
    #[serde(borrow)]
    data: Slot<'a>,
    #[serde(borrow)]
    stale: Slot<'a>,
    #[serde(borrow)]
    error: Slot<'a>,
    #[serde(borrow)]
    settings: Slot<'a>,
    #[serde(borrow)]
    secret_presence: Slot<'a>,
    #[serde(borrow)]
    clock: Slot<'a>,
    #[serde(borrow)]
    locale: Slot<'a>,
    #[serde(borrow)]
    tokens: Slot<'a>,
    #[serde(borrow)]
    actions: Slot<'a>,
}

impl Default for Input<'_> {
    fn default() -> Self {
        Self {
            data: Slot(None),
            stale: Slot(None),
            error: Slot(None),
            settings: Slot(None),
            secret_presence: Slot(None),
            clock: Slot(None),
            locale: Slot(None),
            tokens: Slot(None),
            actions: Slot(None),
        }
    }
}

struct Slot<'a>(Option<&'a RawValue>);

impl<'de: 'a, 'a> Deserialize<'de> for Slot<'a> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        // Explicit null is still a value. In particular it cannot represent
        // an absent secret setting or an absent data snapshot.
        <&'a RawValue>::deserialize(d).map(|v| Self(Some(v)))
    }
}

struct Source<'a> {
    file: &'a str,
    text: &'a str,
}

impl<'a> Source<'a> {
    fn offset(&self, slice: &str) -> usize {
        // All slices are borrowed, verbatim from this request's bounded source.
        slice.as_ptr() as usize - self.text.as_ptr() as usize
    }

    fn issue(&self, kind: DiagKind, raw: Option<&RawValue>) -> Report {
        raw.map_or_else(
            || Report::new(kind, self.file),
            |raw| {
                let slice = raw.get();
                let start = self.offset(slice);
                Report::at(kind, self.file, self.text, start..start + slice.len())
            },
        )
    }

    fn decode<T: Deserialize<'a>>(&self, slice: &'a str) -> Result<T, Report> {
        serde_json::from_str(slice).map_err(|e| {
            let line = slice
                .split_inclusive('\n')
                .take(e.line().saturating_sub(1))
                .map(str::len)
                .sum::<usize>();
            let at = line
                .saturating_add(e.column().saturating_sub(1))
                .min(slice.len());
            let start = self.offset(slice) + at;
            Report::at(
                DiagKind::UiFixture,
                self.file,
                self.text,
                start..start + usize::from(at < slice.len()),
            )
        })
    }

    fn optional<T: Deserialize<'a>>(&self, slot: &Slot<'a>) -> Result<Option<T>, Report> {
        slot.0.map(|raw| self.decode(raw.get())).transpose()
    }
}

pub fn check_data(v: &Value) -> Result<(), Report> {
    checked_data_size(v).map(|_| ())
}

/// The renderer also needs the encoded size before copying a checked root
/// into the VM. Return the count from the same validation pass.
pub(super) fn checked_data_size(v: &Value) -> Result<usize, Report> {
    fn fits(v: &Value, depth: usize, keys: &mut usize, nodes: &mut usize) -> bool {
        let Some(n) = nodes.checked_sub(1) else {
            return false;
        };
        *nodes = n;
        match v {
            Value::String(s) => s.len() <= DATA_STRING,
            Value::Array(a) => {
                depth < DATA_DEPTH
                    && a.len() <= DATA_ARRAY
                    && a.iter().all(|child| fits(child, depth + 1, keys, nodes))
            }
            Value::Object(map) => {
                let Some(k) = keys.checked_sub(map.len()) else {
                    return false;
                };
                *keys = k;
                depth < DATA_DEPTH
                    && map.iter().all(|(key, value)| {
                        key.len() <= DATA_STRING && fits(value, depth + 1, keys, nodes)
                    })
            }
            _ => true,
        }
    }
    let mut keys = DATA_KEYS;
    let mut nodes = DATA_TOTAL;
    let mut left = BytesLeft(DATA_TOTAL);
    if !fits(v, 0, &mut keys, &mut nodes) || serde_json::to_writer(&mut left, v).is_err() {
        return Err(Report::new(DiagKind::UiLimit, ""));
    }
    Ok(DATA_TOTAL - left.0)
}

// The byte cap is applied at read time. Also bound nesting before allocating a
// Value so malformed or very deep input cannot exhaust the deserialiser stack.
fn nesting_fits(bytes: &[u8]) -> bool {
    let (mut depth, mut quoted, mut escaped) = (0usize, false, false);
    for &b in bytes {
        if escaped {
            escaped = false;
        } else if quoted && b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            quoted = !quoted;
        } else if !quoted {
            match b {
                b'[' | b'{' => {
                    // One additional level is the fixture envelope.
                    if depth > DATA_DEPTH {
                        return false;
                    }
                    depth += 1;
                }
                b']' | b'}' => depth = depth.saturating_sub(1),
                _ => {}
            }
        }
    }
    true
}

pub(super) fn fixture_from_bytes(
    file: &str,
    bytes: &[u8],
    schema: &SettingsSchema<'_>,
) -> Result<Fixture, Report> {
    let invalid = || Report::new(DiagKind::UiFixture, file);
    if bytes.len() > DATA_TOTAL || !nesting_fits(bytes) {
        return Err(Report::new(DiagKind::UiLimit, file));
    }
    let text = std::str::from_utf8(bytes).map_err(|_| invalid())?;
    let source = Source { file, text };
    let input: Input<'_> = source.decode(text)?;
    let clock = source
        .optional::<String>(&input.clock)?
        .as_deref()
        .and_then(parse_utc)
        .ok_or_else(|| source.issue(DiagKind::UiClock, input.clock.0))?;
    let locale = source.optional::<Option<String>>(&input.locale)?.flatten();
    if locale
        .as_deref()
        .is_some_and(|s| s.len() > 35 || s.parse::<unic_langid::LanguageIdentifier>().is_err())
    {
        return Err(source.issue(DiagKind::UiFixture, input.locale.0));
    }

    let mut settings = schema.builder();
    for (key, raw) in source
        .optional::<BTreeMap<String, &RawValue>>(&input.settings)?
        .unwrap_or_default()
    {
        let issue = |kind| source.issue(kind, Some(raw));
        // Reject even null for secret fields; never decode their raw values.
        let field = schema.public_field(&key).map_err(issue)?;
        settings
            .insert(field, key, source.decode(raw.get())?)
            .map_err(issue)?;
    }
    for (key, raw) in source
        .optional::<BTreeMap<String, &RawValue>>(&input.secret_presence)?
        .unwrap_or_default()
    {
        settings
            .presence(schema, key, source.decode(raw.get())?)
            .map_err(|kind| source.issue(kind, Some(raw)))?;
    }
    let settings = settings
        .finish()
        .map_err(|kind| source.issue(kind, input.settings.0))?;

    let tokens = Value::Object(
        source
            .optional::<Map<String, Value>>(&input.tokens)?
            .unwrap_or_default(),
    );
    check_data(&tokens).map_err(|r| source.issue(r.diag.kind, input.tokens.0))?;
    let data: Option<Value> = source.optional(&input.data)?;
    if let Some(v) = &data {
        check_data(v).map_err(|r| source.issue(r.diag.kind, input.data.0))?;
    }
    let stale = source.optional::<bool>(&input.stale)?.unwrap_or(false);
    let error = source.optional::<bool>(&input.error)?.unwrap_or(false);
    let snapshot = match (data, stale, error) {
        (None, false, false) => Snapshot::Loading,
        (None, false, true) => Snapshot::Error,
        (Some(v), false, false) => Snapshot::Ready(v),
        (Some(v), true, false) => Snapshot::Stale(v),
        _ => {
            return Err(source.issue(
                DiagKind::UiFixture,
                if error { input.error.0 } else { input.stale.0 },
            ));
        }
    };

    let declarations = source
        .optional::<Vec<&RawValue>>(&input.actions)?
        .unwrap_or_default();
    if declarations.len() > DATA_ARRAY {
        return Err(source.issue(DiagKind::UiLimit, input.actions.0));
    }
    let mut actions = ActionTable::default();
    for raw in declarations {
        let Action { id, args } = source.decode(raw.get())?;
        let key: String = source.decode(id.get())?;
        if !valid_action_id(&key) || actions.0.contains_key(&key) {
            return Err(source.issue(DiagKind::UiFixture, Some(id)));
        }
        let schema: Vec<ArgType> = source.decode(args.get())?;
        if schema.len() > DATA_ARRAY {
            return Err(source.issue(DiagKind::UiLimit, Some(args)));
        }
        actions.0.insert(key, schema);
    }
    Ok(Fixture {
        snapshot,
        settings,
        clock,
        locale,
        tokens,
        actions,
    })
}

/// Parse a complete UTC timestamp. TOML's date parser validates the calendar;
/// additionally require seconds, UTC and no loss of precision or leap seconds.
pub fn parse_utc(s: &str) -> Option<SystemTime> {
    let core = s.strip_suffix('Z').or_else(|| s.strip_suffix("+00:00"))?;
    if core.as_bytes().get(10) != Some(&b'T')
        || core.as_bytes().get(16) != Some(&b':')
        || !(19..=29).contains(&core.len())
    {
        return None;
    }
    let stamp = s.parse::<toml::value::Datetime>().ok()?;
    let (date, time) = (stamp.date?, stamp.time?);
    if time.second > 59 {
        return None;
    }
    fn days_before(year: i64) -> i64 {
        let y = year - 1;
        365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400)
    }
    // Years are bounded to four digits by the parser, so the calendar
    // calculation and the signed seconds count both fit comfortably in i64.
    let year = i64::from(date.year);
    let start =
        [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][usize::from(date.month) - 1];
    let leap = date.month > 2 && days_before(year + 1) - days_before(year) == 366;
    let days =
        days_before(year) - days_before(1970) + start + i64::from(leap) + i64::from(date.day) - 1;
    let secs = days * 86_400
        + i64::from(time.hour) * 3600
        + i64::from(time.minute) * 60
        + i64::from(time.second);
    let d = Duration::from_secs(secs.unsigned_abs());
    let base = if secs < 0 {
        UNIX_EPOCH.checked_sub(d)?
    } else {
        UNIX_EPOCH.checked_add(d)?
    };
    base.checked_add(Duration::from_nanos(u64::from(time.nanosecond)))
}
