//! Six pure filters; the per-evaluation context also supplies private guards
//! inserted by the checked compiler. No user-supplied symbol names reach it.
use super::{EvalContext, Meter, Program, VmValue as V, limits::*};
use crate::plugin_ui::settings::BytesLeft;
use minijinja::{
    Environment, Error, ErrorKind, State,
    value::{Object, ObjectRepr, ValueKind as Kind},
};
use std::sync::Arc;

type Result<T> = std::result::Result<T, Error>;

pub(super) fn install(env: &mut Environment<'static>) {
    env.add_filter(stringify!(percent), percent);
    env.add_filter(stringify!(level), level);
    env.add_filter(stringify!(sort), sort);
    env.add_filter(stringify!(round), round);
    env.add_filter(stringify!(length), length);
    env.add_filter(stringify!(default), default);
}

fn invalid() -> Error {
    ErrorKind::InvalidOperation.into()
}

fn defined(v: &V) -> Result<()> {
    if v.is_undefined() {
        Err(ErrorKind::UndefinedError.into())
    } else {
        Ok(())
    }
}

impl Object for Meter {
    fn repr(self: &Arc<Self>) -> ObjectRepr {
        ObjectRepr::Plain
    }
}

impl Meter {
    fn spend(&self, n: usize) -> Result<()> {
        self.charge(n as u64)
            .map_err(|_| ErrorKind::OutOfFuel.into())
    }
}

fn meter(state: &State<'_, '_>) -> Result<Arc<Meter>> {
    state
        .lookup(stringify!(meter))
        .and_then(|v| v.downcast_object::<Meter>())
        .ok_or_else(invalid)
}

/// This single-field capability contains either a public value or a boolean.
/// No method, subscript or serialization can enumerate other settings.
#[derive(Debug)]
struct Setting {
    key: String,
    value: Option<V>,
    present: Option<bool>,
}

impl Object for Setting {
    fn get_value(self: &Arc<Self>, key: &V) -> Option<V> {
        (key.as_str()? == self.key)
            .then(|| self.value.clone())
            .flatten()
    }

    fn call_method(self: &Arc<Self>, _: &State<'_, '_>, method: &str, args: &[V]) -> Result<V> {
        if let [key] = args
            && method == stringify!(has)
            && key.as_str() == Some(&self.key)
        {
            return self.present.map(V::from).ok_or_else(invalid);
        }
        Err(invalid())
    }
}

pub(super) fn run(
    p: &Program,
    ctx: &EvalContext<'_>,
    meter: &Arc<Meter>,
) -> Result<serde_json::Value> {
    let mut roots = Vec::with_capacity(p.refs.len());
    for r in &p.refs {
        let v = if r.root == stringify!(settings) {
            let key = r.first_field().ok_or_else(invalid)?;
            let (value, present) = if r.presence {
                (None, Some(ctx.settings.has(key)))
            } else {
                let value = ctx.settings.get(key);
                if let Some(s) = value.and_then(serde_json::Value::as_str) {
                    meter.spend(s.len().div_ceil(32))?;
                }
                (value.map(V::from_serialize), None)
            };
            V::from_object(Setting {
                key: key.into(),
                value,
                present,
            })
        } else {
            ctx.roots.get(&r.root).cloned().unwrap_or(V::UNDEFINED)
        };
        roots.push(v);
    }

    let vars: V = [
        (stringify!(r), V::from(roots)),
        (stringify!(k), p.constants.clone()),
        (stringify!(meter), V::from_dyn_object(meter.clone())),
        (stringify!(n), V::from_function(numeric)),
        (stringify!(i), V::from_function(index)),
        (stringify!(b), V::from_function(bounded)),
        (stringify!(member), V::from_function(member)),
        (stringify!(keep), V::from_function(keep)),
        (stringify!(recall), V::from_function(recall)),
        (stringify!(join), V::from_function(join)),
    ]
    .into_iter()
    .collect();
    let result = p.expression.eval(vars)?;
    check(&result, meter)?;
    serde_json::to_value(result).map_err(|_| invalid())
}

pub(super) fn number(v: &V) -> Result<f64> {
    defined(v)?;
    if v.is_integer() && v.as_i64().is_none() && u64::try_from(v.clone()).is_err() {
        return Err(invalid());
    }
    let n = f64::try_from(v.clone())?;
    n.is_finite().then_some(n).ok_or_else(invalid)
}

fn numeric(v: V) -> Result<V> {
    number(&v)?;
    Ok(v)
}

fn index(v: V) -> Result<V> {
    defined(&v)?;
    if v.as_str().is_some() || (v.is_integer() && v.as_i64().is_some()) {
        Ok(v)
    } else {
        Err(invalid())
    }
}

fn join(state: &State<'_, '_>, l: V, r: V) -> Result<V> {
    defined(&l)?;
    defined(&r)?;
    let left = l.as_str().ok_or_else(invalid)?;
    let right = r.as_str().ok_or_else(invalid)?;
    let n = left
        .len()
        .checked_add(right.len())
        .filter(|n| *n <= DATA_STRING)
        .ok_or_else(invalid)?;
    meter(state)?.spend(n.div_ceil(32))?;
    Ok(V::from([left, right].concat()))
}

/// Operands have already passed the aggregate check. In particular a
/// substring query must never implicitly stringify an object or a number.
fn member(needle: V, haystack: V) -> Result<bool> {
    match haystack.kind() {
        Kind::String => {
            let text = haystack.as_str().ok_or_else(invalid)?;
            let sub = needle.as_str().ok_or_else(invalid)?;
            Ok(text.contains(sub))
        }
        Kind::Seq => Ok(haystack.try_iter()?.any(|item| item == needle)),
        Kind::Map if needle.kind() == Kind::String => {
            Ok(!haystack.get_item(&needle)?.is_undefined())
        }
        Kind::Map => Ok(false),
        _ => Err(invalid()),
    }
}

// These slots are private to the current VM evaluation. Each comparison
// chain uses its own slot so an inner chain cannot change an outer operand.
fn keep(state: &State<'_, '_>, slot: usize, value: V) -> V {
    state.set_temp(&slot.to_string(), value.clone());
    value
}

fn recall(state: &State<'_, '_>, slot: usize) -> Result<V> {
    state.get_temp(&slot.to_string()).ok_or_else(invalid)
}

fn bounded(state: &State<'_, '_>, value: V) -> Result<V> {
    check(&value, meter(state)?.as_ref())?;
    Ok(value)
}

/// Preflight without materializing a JSON copy. In particular serde alone
/// would silently turn undefined and infinite numbers into null.
fn check(value: &V, meter: &Meter) -> Result<()> {
    fn visit(v: &V, meter: &Meter, depth: usize, keys: &mut usize) -> Result<()> {
        meter.spend(1)?;
        defined(v)?;
        match v.kind() {
            Kind::Bool | Kind::None => {}
            Kind::Number => {
                number(v)?;
            }
            Kind::String => {
                let len = v.as_str().ok_or_else(invalid)?.len();
                if len > DATA_STRING {
                    return Err(invalid());
                }
                meter.spend(len.div_ceil(32))?;
            }
            Kind::Seq if depth < DATA_DEPTH && v.len().is_some_and(|n| n <= DATA_ARRAY) => {
                for item in v.try_iter()? {
                    visit(&item, meter, depth + 1, keys)?;
                }
            }
            Kind::Map if depth < DATA_DEPTH => {
                *keys = keys
                    .checked_sub(v.len().ok_or_else(invalid)?)
                    .ok_or_else(invalid)?;
                for key in v.try_iter()? {
                    if key.as_str().is_none() {
                        return Err(invalid());
                    }
                    visit(&key, meter, depth + 1, keys)?;
                    visit(&v.get_item(&key)?, meter, depth + 1, keys)?;
                }
            }
            _ => return Err(invalid()),
        }
        Ok(())
    }

    let mut keys = DATA_KEYS;
    visit(value, meter, 0, &mut keys)?;
    if matches!(value.kind(), Kind::Map | Kind::Seq) {
        serde_json::to_writer(BytesLeft(DATA_TOTAL), value).map_err(|_| invalid())?;
    }
    Ok(())
}

fn percent(x: V, args: &[V]) -> Result<f64> {
    let max = args.first().map_or(Ok(100.0), number)?;
    let result = number(&x)? / max * 100.0;
    (max > 0.0 && result.is_finite())
        .then_some(result)
        .ok_or_else(invalid)
}

fn level(x: V, thresholds: V) -> Result<&'static str> {
    defined(&thresholds)?;
    if thresholds.kind() != Kind::Seq || thresholds.len() != Some(2) {
        return Err(invalid());
    }
    let x = number(&x)?;
    let warn = number(&thresholds.get_item_by_index(0)?)?;
    let critical = number(&thresholds.get_item_by_index(1)?)?;
    if !(0.0..=100.0).contains(&x)
        || !(0.0..=100.0).contains(&warn)
        || !(0.0..warn).contains(&critical)
    {
        return Err(invalid());
    }
    Ok(if x <= critical {
        stringify!(critical)
    } else if x <= warn {
        stringify!(warn)
    } else {
        stringify!(ok)
    })
}

fn round(x: V, args: &[V]) -> Result<V> {
    let n = number(&x)?;
    let digits = match args.first() {
        None => 0,
        Some(v) => {
            defined(v)?;
            if !v.is_integer() {
                return Err(invalid());
            }
            i32::try_from(v.clone())?
        }
    };
    if !(-15..=15).contains(&digits) {
        return Err(invalid());
    }
    if digits >= 0 && x.is_integer() {
        return Ok(x);
    }
    let factor = 10_f64.powi(digits);
    let result = (n * factor).round() / factor;
    if !result.is_finite() {
        return Err(invalid());
    }
    if digits == 0 && (i64::MIN as f64..-(i64::MIN as f64)).contains(&result) {
        return Ok(V::from(result as i64));
    }
    Ok(V::from(result))
}

fn default(x: V, fallback: V) -> Result<V> {
    defined(&fallback)?;
    Ok(if x.is_undefined() { fallback } else { x })
}

fn length(state: &State<'_, '_>, x: V) -> Result<usize> {
    defined(&x)?;
    if let Some(s) = x.as_str() {
        meter(state)?.spend(s.len().div_ceil(32))?;
    }
    x.len().ok_or_else(invalid)
}

fn sort(state: &State<'_, '_>, list: V, key: V) -> Result<V> {
    defined(&list)?;
    defined(&key)?;
    let key = key.as_str().filter(|s| !s.is_empty()).ok_or_else(invalid)?;
    let n = list
        .len()
        .filter(|&n| n <= DATA_ARRAY && list.kind() == Kind::Seq)
        .ok_or_else(invalid)?;
    let log = n.checked_next_power_of_two().ok_or_else(invalid)?.ilog2() as usize;
    let meter = meter(state)?;
    meter.spend(n.checked_mul(log + 1).ok_or_else(invalid)?)?;
    let mut entries = Vec::with_capacity(n);
    let mut kind = None;
    for row in list.try_iter()? {
        if row.kind() != Kind::Map {
            return Err(invalid());
        }
        let k = row.get_attr(key)?;
        defined(&k)?;
        if !matches!(k.kind(), Kind::Bool | Kind::Number | Kind::String)
            || kind.is_some_and(|seen| seen != k.kind())
        {
            return Err(invalid());
        }
        if k.is_number() {
            number(&k)?;
        }
        if let Some(s) = k.as_str() {
            meter.spend(s.len().div_ceil(32) * log)?;
        }
        kind = Some(k.kind());
        entries.push((k, row));
    }
    // Stable sort with the scalar key resolved once, never during comparison.
    entries.sort_by(|(a, _), (b, _)| a.cmp(b));
    Ok(entries.into_iter().map(|(_, row)| row).collect())
}
