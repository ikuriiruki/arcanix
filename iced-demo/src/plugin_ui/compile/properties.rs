use super::*;

const BIND_VALUE: &str = "bind-value"; // i18n-ignore: control binding
const LOCAL: &str = "local."; // i18n-ignore: writable scope
const SETTINGS: &str = "settings."; // i18n-ignore: reserved form scope

fn forbidden(a: &XAttr) -> bool {
    matches!(
        a.name.as_str(),
        stringify!(surface) | stringify!(variant) | stringify!(style)
    ) && matches!(
        a.value.to_ascii_lowercase().as_str(),
        stringify!(warning)
            | stringify!(dialog)
            | stringify!(scrim)
            | stringify!(confirm)
            | stringify!(danger)
    )
}

fn asset(slot: &AttrSpec) -> bool {
    matches!(slot.ty, AttrType::Icon | AttrType::Image | AttrType::Path)
}

fn number(s: &str) -> Option<Value> {
    s.parse::<f64>()
        .ok()
        .filter(|x| x.is_finite())
        .map(Value::from)
}

fn input_number(x: &XNode, slot: &AttrSpec) -> bool {
    slot.rule == Rule::Input
        && x.attr(stringify!(type))
            .is_some_and(|a| a.value == stringify!(number))
}

impl Compiler<'_, '_> {
    fn validate(
        &self,
        x: &XNode,
        slot: &AttrSpec,
        a: &XAttr,
        v: &Value,
        literal: bool,
    ) -> Check<()> {
        if asset(slot) {
            if !v
                .as_str()
                .is_some_and(|s| slot.accepts_asset(&self.files.images, s, literal))
            {
                return Err(self.err(a, UiAsset));
            }
        } else if !slot.accepts_value(v)
            || slot.rule == Rule::Input && input_number(x, slot) != v.is_number()
        {
            return Err(self.err(a, UiAttributeType));
        }
        Ok(())
    }

    fn literal(&self, x: &XNode, slot: &AttrSpec, a: &XAttr) -> Check<Value> {
        let s = a.value.as_str();
        if !slot.accepts_literal(s) {
            let code = if asset(slot) {
                UiAsset
            } else if forbidden(a) {
                UiForbiddenStyle
            } else {
                UiAttributeType
            };
            return Err(self.err(a, code));
        }
        let value = match slot.ty {
            AttrType::Number => number(s),
            AttrType::Bool => s.parse().ok().map(Value::Bool),
            AttrType::Json => serde_json::from_str(s).ok(),
            _ if input_number(x, slot) => number(s),
            _ => Some(Value::String(s.into())),
        }
        .ok_or_else(|| self.err(a, UiAttributeType))?;
        self.validate(x, slot, a, &value, true)?;
        if slot.rule == Rule::Labels {
            for id in value
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
            {
                self.strings
                    .check_args(id, &BTreeSet::new())
                    .map_err(|kind| self.err(a, kind))?;
            }
        }
        Ok(value)
    }

    fn property_expr(&mut self, x: &XNode, slot: &AttrSpec, a: &XAttr) -> Check<ExprId> {
        let id = self.expression(a)?;
        if let Form::Literal(value) = self.exprs.form(id) {
            self.validate(x, slot, a, value, false)?;
        } else {
            let required = match slot.ty {
                AttrType::Bool => PropType::Bool,
                AttrType::Number => PropType::Number,
                _ if input_number(x, slot) => PropType::Number,
                _ => PropType::String,
            };
            self.require_type(id, Expected::Exactly(required), a, UiAttributeType)?;
        }
        Ok(id)
    }

    fn label(&mut self, id: &XAttr, args: Option<&XAttr>, time: bool) -> Check<Prop> {
        let mut compiled = vec![];
        let mut names = BTreeSet::new();
        if time {
            names.insert(stringify!(time));
        }
        let values;
        if let Some(a) = args {
            values = decl::object(&a.value).ok_or_else(|| self.err(a, UiFluentArgs))?;
            for (key, value) in &values {
                if !names.insert(key.as_str()) {
                    return Err(self.err(a, UiFluentArgs));
                }
                let src = value.as_str().ok_or_else(|| self.err(a, UiFluentArgs))?;
                let expr = self.compile_part(a, src, None)?;
                self.require_type(expr, Expected::Fluent, a, UiFluentArgs)?;
                compiled.push((key.clone(), expr));
            }
        }
        self.strings.check_args(&id.value, &names).map_err(|kind| {
            self.err(
                if kind == UiFluentArgs {
                    args.unwrap_or(id)
                } else {
                    id
                },
                kind,
            )
        })?;
        Ok(Prop::Text(TextSrc::Id {
            id: id.value.clone(),
            args: compiled,
        }))
    }

    fn events(&mut self, x: &XNode, spec: &ElementSpec) -> Check<Vec<(&'static str, Handler)>> {
        let mut events = vec![];
        for a in &x.attrs {
            let name = a.name.as_str();
            if DIRECTIVES.contains(&name) {
                continue;
            }
            if name == BIND_VALUE && a.value.starts_with(SETTINGS) {
                return Err(self.err(a, UiReserved));
            }
            if let Some(event) = name.strip_prefix(ON) {
                let event = spec
                    .events
                    .iter()
                    .copied()
                    .find(|&e| e == event)
                    .ok_or_else(|| self.err(a, UiUnknownAttribute))?;
                events.push((event, self.handler(a)?));
                continue;
            }
            if forbidden(a) {
                return Err(self.err(a, UiForbiddenStyle));
            }
            let valid = if let Some(key) = name.strip_prefix(EXPR) {
                spec.attr(key).is_some_and(|s| s.expr)
            } else if let Some(key) = name.strip_prefix(BIND) {
                spec.attr(key).is_some_and(|s| s.bind)
            } else {
                spec.attr(name).is_some()
            };
            if !valid {
                return Err(self.err(a, UiUnknownAttribute));
            }
        }
        Ok(events)
    }

    fn property(
        &mut self,
        x: &XNode,
        slot: &AttrSpec,
        binding: &mut Option<Binding>,
    ) -> Check<Option<Prop>> {
        let name = slot.name;
        let text = slot.rule == Rule::TextSlot;
        let literal = x.attr(name);
        let expr = x.attr(&[EXPR, name].concat());
        let bound = if slot.bind { x.attr(BIND_VALUE) } else { None };
        let id = if text {
            x.attr(&[name, ID].concat())
        } else {
            None
        };
        let args = if text {
            x.attr(&[name, ARGS].concat())
        } else {
            None
        };
        if let Some(second) = [literal, expr, bound, id].into_iter().flatten().nth(1) {
            return Err(self.err(second, UiPropertyConflict));
        }
        if let Some(a) = id {
            return self.label(a, args, false).map(Some);
        }
        if let Some(a) = args {
            return Err(self.err(a, UiFluentArgs));
        }
        if let Some(a) = bound {
            let key = a
                .value
                .strip_prefix(LOCAL)
                .filter(|k| decl::ident(k))
                .ok_or_else(|| self.err(a, UiBinding))?;
            *binding = Some(Binding {
                key: key.into(),
                site: self.source.site(a.range.clone()),
            });
            return Ok(None);
        }
        if let Some(a) = expr {
            let id = self.property_expr(x, slot, a)?;
            return Ok(Some(if text {
                Prop::Text(TextSrc::Expr(id))
            } else {
                Prop::Expr(id)
            }));
        }
        if let Some(a) = literal {
            let value = self.literal(x, slot, a)?;
            return Ok(Some(if text {
                Prop::Text(TextSrc::Lit(a.value.clone()))
            } else {
                Prop::Lit(value)
            }));
        }
        if slot.required {
            return Err(self.node_err(x, UiMissingAttribute));
        }
        if let Some(s) = slot.default {
            let default = XAttr {
                name: name.into(),
                value: s.into(),
                range: x.range.clone(),
            };
            return self.literal(x, slot, &default).map(Prop::Lit).map(Some);
        }
        Ok(None)
    }

    pub(super) fn element(&mut self, x: &XNode, spec: &'static ElementSpec) -> Check<NodeKind> {
        let events = self.events(x, spec)?;
        let mut binding = None;
        let mut props = vec![];
        for slot in spec.attrs {
            // -id and -args are alternatives of the base property, never
            // standalone properties. Time has an implicit formatted argument.
            if slot.ty == AttrType::FluentId || slot.rule == Rule::Args {
                continue;
            }
            if let Some(prop) = self.property(x, slot, &mut binding)? {
                props.push((slot.name, prop));
            }
        }
        if spec.group == PropertyGroup::Time {
            match props
                .iter()
                .filter(|(k, _)| matches!(*k, stringify!(at) | stringify!(timer)))
                .count()
            {
                0 => return Err(self.node_err(x, UiMissingAttribute)),
                1 => {}
                _ => return Err(self.node_err(x, UiPropertyConflict)),
            }
            let id = x.attr("text-id"); // i18n-ignore: typed time label
            let args = x.attr("text-args"); // i18n-ignore: typed time arguments
            if let Some(id) = id {
                props.push((stringify!(text), self.label(id, args, true)?));
            } else if let Some(a) = args {
                return Err(self.err(a, UiFluentArgs));
            }
        }
        if !control(spec, &props, None, self.exprs) {
            return Err(self.node_err(x, UiAttributeType));
        }
        let children = self.children(x, spec)?;
        Ok(NodeKind::El {
            spec,
            props,
            events,
            binding,
            children,
        })
    }
}

/// Validate constraints as soon as all the operands are known. Do not mix
/// unknown dynamic min/max with registry defaults when checking a slider.
pub(super) fn control(
    spec: &ElementSpec,
    props: &Props,
    init: Option<&Value>,
    exprs: &Exprs,
) -> bool {
    let get = |name: &str| {
        props
            .iter()
            .find(|(k, _)| *k == name)
            .and_then(|(_, p)| match p {
                Prop::Lit(v) => Some(v),
                Prop::Expr(id) => {
                    if let Form::Literal(v) = exprs.form(*id) {
                        Some(v)
                    } else {
                        None
                    }
                }
                _ => None,
            })
    };
    let value = init.or_else(|| get(stringify!(value)));
    match spec.group {
        PropertyGroup::Choices => {
            let Some(values) = get(stringify!(values)).and_then(Value::as_array) else {
                return false;
            };
            if get(stringify!(labels))
                .and_then(Value::as_array)
                .is_none_or(|v| v.len() != values.len())
            {
                return false;
            }
        }
        PropertyGroup::Slider => {
            let min = get(stringify!(min)).and_then(Value::as_f64);
            let max = get(stringify!(max)).and_then(Value::as_f64);
            if let (Some(a), Some(b)) = (min, max)
                && (a >= b || !(b - a).is_finite())
            {
                return false;
            }
            if let Some(v) = value {
                let Some(v) = v.as_f64() else { return false };
                if min.is_some_and(|n| v < n) || max.is_some_and(|n| v > n) {
                    return false;
                }
            }
            return true;
        }
        _ => {}
    }
    value.is_none_or(|v| spec.accepts_control_value(v, get))
}
