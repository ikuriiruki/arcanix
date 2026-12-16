//! Parse event handlers as inert data. No model mutations or calls happen here.
use super::{ExprError, ExprId, Exprs, limits};
use crate::theme::DiagKind::*;
use minijinja::machinery::{ast::Expr, parse_expr};
use std::ops::Range;

#[derive(Clone, Debug)]
pub struct Handler {
    pub assigns: Vec<(String, ExprId)>,
    pub effect: Option<EffectSpec>,
    /// Decoded attribute offsets, in the same order as assignments.
    pub assign_ranges: Vec<Range<usize>>,
    pub effect_range: Option<Range<usize>>,
}

#[derive(Clone, Debug)]
pub enum EffectSpec {
    Action { id: String, args: Vec<ExprId> },
    Open { window: String },
}

fn syntax(offset: usize) -> ExprError {
    ExprError::new(UiHandlerSyntax).at(offset)
}

fn trim(s: &str, base: usize) -> (usize, &str) {
    let v = s.trim_start();
    (base + (s.len() - v.len()), v.trim_end())
}

/// Only split at the outermost level. Retain the byte offsets of each term
/// so a filter typo in, say, the third argument points at the actual filter.
fn split(src: &str, base: usize, sep: char) -> Result<Vec<(usize, &str)>, ExprError> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quote = None;
    let mut escape = false;
    let mut closing = Vec::new();
    for (i, ch) in src.char_indices() {
        if let Some(q) = quote {
            if escape {
                escape = false;
            } else if ch == '\\' {
                escape = true;
            } else if ch == q {
                quote = None;
            }
            continue;
        }
        match ch {
            '"' | '\'' => quote = Some(ch),
            '(' => closing.push(')'),
            '[' => closing.push(']'),
            '{' => closing.push('}'),
            ')' | ']' | '}' => {
                if closing.pop() != Some(ch) {
                    return Err(syntax(base + i));
                }
            }
            c if c == sep && closing.is_empty() => {
                parts.push(trim(&src[start..i], base + start));
                start = i + 1;
            }
            _ => {}
        }
    }
    if quote.is_some() || !closing.is_empty() {
        return Err(syntax(base + src.len()));
    }
    parts.push(trim(&src[start..], base + start));
    Ok(parts)
}

fn effect(
    name: &str,
    args: &str,
    base: usize,
    exprs: &mut Exprs,
    roots: &[&str],
) -> Result<EffectSpec, ExprError> {
    let parts = split(args, base, ',')?;
    let (at, first) = parts[0];
    if first.len() > limits::EXPR_BYTES {
        return Err(ExprError::new(UiLimit).at(at));
    }
    if !first.starts_with(['\'', '"']) {
        return Err(syntax(at));
    }
    let Expr::Const(c) = parse_expr(first).map_err(|_| syntax(at))? else {
        return Err(syntax(at));
    };
    let id = c.value.as_str().ok_or_else(|| syntax(at))?.to_owned();
    if name == stringify!(open) {
        if parts.len() != 1 {
            return Err(syntax(parts[1].0));
        }
        return Ok(EffectSpec::Open { window: id });
    }
    let mut args = Vec::new();
    for &(at, arg) in &parts[1..] {
        if arg.is_empty() {
            return Err(syntax(at));
        }
        args.push(exprs.compile_at(arg, roots, at)?);
    }
    Ok(EffectSpec::Action { id, args })
}

pub fn parse_handler(src: &str, exprs: &mut Exprs, roots: &[&str]) -> Result<Handler, ExprError> {
    if src.len() > limits::ATTRIBUTE_BYTES {
        return Err(ExprError::new(UiLimit));
    }
    let mut handler = Handler {
        assigns: Vec::new(),
        effect: None,
        assign_ranges: Vec::new(),
        effect_range: None,
    };
    let mut parts = split(src, 0, ';')?;
    if parts.len() > 1 && parts.last().is_some_and(|(_, s)| s.is_empty()) {
        parts.pop();
    }
    for (at, stmt) in parts {
        let range = at..at + stmt.len();
        if let Some((head, tail)) = stmt.split_once('(')
            && matches!(head.trim(), stringify!(action) | stringify!(open))
        {
            if handler.effect.is_some() {
                return Err(ExprError::new(UiHandlerTwoEffects).at(at));
            }
            let args = tail.strip_suffix(')').ok_or_else(|| syntax(at))?;
            handler.effect = Some(effect(
                head.trim(),
                args,
                at + head.len() + 1,
                exprs,
                roots,
            )?);
            handler.effect_range = Some(range);
            continue;
        }
        if handler.effect.is_some() {
            return Err(ExprError::new(UiHandlerEffectNotLast).at(at));
        }
        let (target, rhs) = stmt.split_once('=').ok_or_else(|| syntax(at))?;
        let key = target
            .trim()
            .strip_prefix("local.") // i18n-ignore: only writable root
            .filter(|s| {
                !s.is_empty()
                    && !s.as_bytes()[0].is_ascii_digit()
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            })
            .ok_or_else(|| ExprError::new(UiHandlerAssignTarget).at(at))?;
        let (start, rhs) = trim(rhs, at + target.len() + 1);
        let id = exprs.compile_at(rhs, roots, start)?;
        handler.assigns.push((key.into(), id));
        handler.assign_ranges.push(range);
    }
    Ok(handler)
}
