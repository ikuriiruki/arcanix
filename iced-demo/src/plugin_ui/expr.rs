//! Package-owned, loop-free expressions. Only the immutable VM environment is
//! shared between packages; counters, scopes and program storage are not.
mod ast;
mod vm;

use super::{FieldDecl, FieldKind, Settings, limits};
use crate::theme::DiagKind::{self, *};
use minijinja::{
    Environment, ErrorKind, Expression, UndefinedBehavior, Value as VmValue,
    machinery::{CodeGenerator, parse_expr},
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    ops::Range,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicU64, Ordering},
    },
};

static ENV: LazyLock<Environment<'static>> = LazyLock::new(|| {
    let mut env = Environment::empty();
    env.set_undefined_behavior(UndefinedBehavior::Strict);
    env.set_fuel(Some(limits::RENDER_BUDGET));
    vm::install(&mut env);
    env
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ExprId(u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PathPart {
    Field(String),
    Index(i64),
    Dynamic,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExprRef {
    pub root: String,
    pub path: Vec<PathPart>,
    /// Relative to the decoded attribute, including the prefix of a handler.
    pub range: Range<usize>,
    pub presence: bool,
}

impl ExprRef {
    pub fn first_field(&self) -> Option<&str> {
        match self.path.first() {
            Some(PathPart::Field(key)) => Some(key),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExprError {
    pub kind: DiagKind,
    pub code: &'static str,
    pub offset: Option<usize>,
    pub suggestion: Option<String>,
    pub(super) fixture_missing: bool,
}

impl ExprError {
    pub(super) fn new(kind: DiagKind) -> Self {
        Self {
            kind,
            code: kind.id().trim_start_matches("error-"), // i18n-ignore: diagnostic id prefix
            offset: None,
            suggestion: None,
            fixture_missing: false,
        }
    }

    pub(super) fn at(mut self, offset: usize) -> Self {
        self.offset = Some(offset);
        self
    }
}

impl From<minijinja::Error> for ExprError {
    fn from(error: minijinja::Error) -> Self {
        // Do not leak excerpts, argument values or VM exception messages.
        let mut result = Self::new(match error.kind() {
            ErrorKind::OutOfFuel => UiBudget,
            ErrorKind::UndefinedError => UiExprUndefined,
            ErrorKind::SyntaxError | ErrorKind::BadEscape => UiExprSyntax,
            ErrorKind::UnknownFilter => UiExprFilter,
            _ => UiExprValue,
        });
        result.fixture_missing = result.kind == UiExprUndefined
            && std::error::Error::source(&error).is_some_and(|e| e.is::<vm::FixtureMissing>());
        result
    }
}

/// A render-local handle is needed by VM filters (which must be Send + Sync).
/// Only this render's evaluation context ever receives a handle to it.
#[derive(Debug)]
struct Meter(AtomicU64);

impl Meter {
    fn charge(&self, n: u64) -> Result<(), ExprError> {
        self.0
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |v| v.checked_sub(n))
            .map(|_| ())
            .map_err(|_| ExprError::new(UiBudget))
    }
}

#[derive(Debug)]
pub struct RenderBudget {
    meter: Arc<Meter>,
    nodes_left: usize,
    retained_left: usize,
    text_left: usize,
}

impl Default for RenderBudget {
    fn default() -> Self {
        Self::limited(limits::RENDER_BUDGET)
    }
}

impl RenderBudget {
    pub fn limited(units: u64) -> Self {
        Self {
            meter: Arc::new(Meter(AtomicU64::new(units.min(limits::RENDER_BUDGET)))),
            nodes_left: limits::EXPANDED_NODES,
            retained_left: limits::DATA_TOTAL,
            text_left: limits::OUTPUT_TEXT,
        }
    }

    pub fn remaining(&self) -> u64 {
        self.meter.0.load(Ordering::Relaxed)
    }

    pub fn charge(&mut self, n: u64) -> Result<(), ExprError> {
        self.meter.charge(n)
    }

    pub fn expand(&mut self, depth: usize) -> Result<(), ExprError> {
        self.charge(1)?;
        self.nodes_left = self
            .nodes_left
            .checked_sub(1)
            .filter(|_| depth <= limits::EXPANDED_DEPTH)
            .ok_or_else(|| ExprError::new(UiBudget))?;
        Ok(())
    }

    pub fn retain(&mut self, bytes: usize) -> Result<(), ExprError> {
        self.retained_left = self
            .retained_left
            .checked_sub(bytes)
            .ok_or_else(|| ExprError::new(UiBudget))?;
        self.charge(1 + bytes.div_ceil(32) as u64)
    }

    pub fn text(&mut self, bytes: usize) -> Result<(), ExprError> {
        self.text_left = self
            .text_left
            .checked_sub(bytes)
            .ok_or_else(|| ExprError::new(UiBudget))?;
        self.charge(1 + bytes.div_ceil(32) as u64)
    }

    /// Each UI pass (including language changes) resumes the worker's
    /// remaining allowance once, not once per label or subtree.
    pub(super) fn continuation(&self) -> Self {
        Self {
            nodes_left: 0,
            retained_left: self.retained_left,
            text_left: self.text_left,
            ..Self::limited(self.remaining())
        }
    }

    pub fn text_left(&self) -> usize {
        self.text_left
    }
}

/// Build once per checked snapshot/window. Clones share VM values (including
/// the entire data tree); bind only the new loop variable or component props.
#[derive(Clone)]
pub struct EvalContext<'a> {
    roots: BTreeMap<String, VmValue>,
    settings: &'a Settings,
    track_fixture: bool,
}

impl<'a> EvalContext<'a> {
    pub fn new(
        data: &Value,
        local: &Value,
        settings: &'a Settings,
        theme: &Value,
    ) -> Result<Self, ExprError> {
        Self::roots(data, local, settings, theme, |_| Ok(()))
    }

    pub(super) fn roots(
        data: &Value,
        local: &Value,
        settings: &'a Settings,
        theme: &Value,
        mut charge: impl FnMut(usize) -> Result<(), ExprError>,
    ) -> Result<Self, ExprError> {
        let mut roots = BTreeMap::new();
        for (name, value) in [
            (stringify!(data), data),
            (stringify!(local), local),
            (stringify!(theme), theme),
        ] {
            let bytes = super::fixtures::checked_data_size(value)
                .map_err(|e| ExprError::new(e.diag.kind))?;
            charge(bytes)?;
            roots.insert(name.into(), VmValue::from_serialize(value));
        }
        Ok(Self {
            roots,
            settings,
            track_fixture: false,
        })
    }

    pub(super) fn observe_fixture(&mut self) {
        self.track_fixture = true;
        // A missing theme key is a template error regardless of fixture.
        if let Some(value) = self.roots.get_mut(stringify!(data)) {
            *value = vm::fixture_container(std::mem::take(value));
        }
    }

    /// Only binding names are copied; VM containers and the settings
    /// reference are shared, regardless of snapshot size.
    pub(super) fn fork(&self, budget: &mut RenderBudget) -> Result<Self, ExprError> {
        for name in self.roots.keys() {
            budget.charge(1 + name.len().div_ceil(32) as u64)?;
        }
        Ok(self.clone())
    }

    /// Check once at the conversion boundary, never per expression or path.
    pub fn bind(&mut self, name: &str, value: &Value) -> Result<(), ExprError> {
        Self::check_binding(name, value)?;
        self.roots
            .insert(name.into(), VmValue::from_serialize(value));
        Ok(())
    }

    pub(super) fn bind_evaluated(
        &mut self,
        name: &str,
        value: &Value,
        vm: VmValue,
    ) -> Result<(), ExprError> {
        Self::check_binding(name, value)?;
        self.roots.insert(name.into(), vm);
        Ok(())
    }

    fn check_binding(name: &str, value: &Value) -> Result<(), ExprError> {
        if name == stringify!(settings) {
            return Err(ExprError::new(UiSecret));
        }
        super::check_data(value).map_err(|e| ExprError::new(e.diag.kind))
    }
}

/// The renderer binds the checked VM value to preserve provenance across
/// loop and component scopes; consumers outside the VM receive only JSON.
pub(super) struct Evaluated {
    pub json: Value,
    pub vm: VmValue,
}

/// Small, conservative facts about the validated AST. Keep them alongside
/// each program so the template compiler never reparses or evaluates a
/// user expression to learn the type or link a selected row.
#[derive(Debug)]
pub(super) enum Form {
    Literal(Value),
    Type(super::ArgType),
    Access,
    PathEquality,
    Unknown,
}

#[derive(Debug)]
struct Program {
    form: Form,
    expression: Expression<'static, 'static>,
    fuel: u64,
    refs: Vec<ExprRef>,
    constants: VmValue,
    source: Range<usize>,
}

#[derive(Debug, Default)]
pub struct Exprs {
    #[cfg(test)]
    evaluations: AtomicU64,
    programs: Vec<Program>,
    // No defaults or values: just declared names and their secrecy.
    fields: BTreeMap<String, bool>,
}

impl Exprs {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_fields(fields: &[FieldDecl]) -> Self {
        Self {
            fields: fields
                .iter()
                .map(|f| (f.key.clone(), f.kind == FieldKind::Secret))
                .collect(),
            ..Self::default()
        }
    }

    pub(super) fn form(&self, id: ExprId) -> &Form {
        &self.programs[id.0 as usize].form
    }

    pub fn references(&self, id: ExprId) -> &[ExprRef] {
        self.programs.get(id.0 as usize).map_or(&[], |p| &p.refs)
    }

    pub fn span(&self, id: ExprId) -> Option<Range<usize>> {
        self.programs.get(id.0 as usize).map(|p| p.source.clone())
    }

    pub fn compile(&mut self, src: &str, roots: &[&str]) -> Result<ExprId, ExprError> {
        self.compile_at(src, roots, 0)
    }

    pub(super) fn compile_at(
        &mut self,
        src: &str,
        roots: &[&str],
        start: usize,
    ) -> Result<ExprId, ExprError> {
        if src.len() > limits::EXPR_BYTES {
            return Err(ExprError::new(UiLimit).at(start));
        }
        let tree = parse_expr(src).map_err(|_| ExprError::new(UiExprSyntax).at(start))?;
        let mut builder = ast::Builder::new(roots, &self.fields, start);
        let source = builder.emit(&tree, 1)?;
        // Never run MiniJinja's constant folder on unverified operands.
        // Our emitted expression has no loops or backward jumps; every VM
        // instruction in 2.24 costs at most one unit, including short circuits.
        let fuel = {
            let checked = parse_expr(&source)?;
            let mut generator = CodeGenerator::new("", &source);
            generator.compile_expr(&checked);
            u64::from(generator.next_instruction())
        };
        let id = ExprId(u32::try_from(self.programs.len()).map_err(|_| ExprError::new(UiLimit))?);
        self.programs.push(Program {
            form: ast::form(&tree),
            expression: ENV.compile_expression_owned(source)?,
            fuel,
            refs: builder.refs,
            constants: VmValue::from(builder.constants),
            source: start..start + src.len(),
        });
        Ok(id)
    }

    #[cfg(test)]
    pub(super) fn evaluation_count(&self) -> u64 {
        self.evaluations.load(Ordering::Relaxed)
    }

    pub fn eval(
        &self,
        id: ExprId,
        ctx: &EvalContext<'_>,
        budget: &mut RenderBudget,
    ) -> Result<Value, ExprError> {
        self.eval_value(id, ctx, budget).map(|result| result.json)
    }

    pub(super) fn eval_value(
        &self,
        id: ExprId,
        ctx: &EvalContext<'_>,
        budget: &mut RenderBudget,
    ) -> Result<Evaluated, ExprError> {
        #[cfg(test)]
        self.evaluations.fetch_add(1, Ordering::Relaxed);
        let p = self
            .programs
            .get(id.0 as usize)
            .ok_or_else(|| ExprError::new(UiExprValue))?;
        budget.charge(p.fuel)?;
        vm::run(p, ctx, &budget.meter).map_err(|e| ExprError::from(e).at(p.source.start))
    }
}
