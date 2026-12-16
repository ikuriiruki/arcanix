//! Validate the *original* AST, including unreachable branches, before compiling
//! a loop-free VM program. User names and constants become slots, never source.
//! Generated guards are private context entries, not callable template globals.
use super::*;
use minijinja::machinery::ast::{
    BinOpKind as Bin, CallArg, CompareOpKind as Cmp, Expr, UnaryOpKind,
};
use std::{collections::BTreeSet, fmt::Write};

pub(super) struct Builder<'a> {
    roots: &'a [&'a str],
    fields: &'a BTreeMap<String, bool>,
    start: usize,
    next_chain: usize,
    pub refs: Vec<ExprRef>,
    pub constants: Vec<VmValue>,
}

impl<'a> Builder<'a> {
    pub fn new(roots: &'a [&'a str], fields: &'a BTreeMap<String, bool>, start: usize) -> Self {
        Self {
            roots,
            fields,
            start,
            next_chain: 0,
            refs: Vec::new(),
            constants: Vec::new(),
        }
    }

    fn error(&self, node: &Expr<'_>, kind: DiagKind) -> ExprError {
        ExprError::new(kind).at(self.start + node.span().start_offset as usize)
    }

    fn root(&self, node: &Expr<'_>, id: &str) -> Result<(), ExprError> {
        if self.roots.contains(&id) {
            return Ok(());
        }
        let mut err = self.error(node, UiExprRoot);
        err.suggestion = self
            .roots
            .iter()
            .find(|r| close(id, r))
            .map(|r| r.to_string());
        Err(err)
    }

    fn constant(&mut self, value: VmValue) -> String {
        let i = self.constants.len();
        self.constants.push(value);
        format!("k[{i}]") // i18n-ignore: compiler constant slot
    }

    fn field(&self, key: &str, presence: bool, node: &Expr<'_>) -> Result<(), ExprError> {
        match self.fields.get(key) {
            Some(true) if !presence => Err(self.error(node, UiSecret)),
            None => Err(self.error(node, UiSettings)),
            _ => Ok(()),
        }
    }

    fn access(&mut self, node: &Expr<'_>, mut depth: usize) -> Result<String, ExprError> {
        let mut base = node;
        let mut links = Vec::new();
        while let Expr::GetAttr(_) | Expr::GetItem(_) = base {
            depth += 1;
            if depth > limits::AST_DEPTH {
                return Err(self.error(base, UiLimit));
            }
            links.push((base, depth));
            base = match base {
                Expr::GetAttr(a) => &a.expr,
                Expr::GetItem(i) => &i.expr,
                _ => unreachable!(),
            };
        }

        let mut path = Vec::new();
        let mut suffix = String::new();
        for (link, level) in links.into_iter().rev() {
            let (part, key) = match link {
                Expr::GetAttr(a) => (
                    PathPart::Field(a.name.into()),
                    self.constant(VmValue::from(a.name)),
                ),
                Expr::GetItem(i) => {
                    let sub = &i.subscript_expr;
                    let part = match sub {
                        Expr::Const(c) if c.value.as_str().is_some() => {
                            PathPart::Field(c.value.as_str().unwrap().into())
                        }
                        Expr::Const(c) if c.value.is_integer() => PathPart::Index(
                            c.value
                                .as_i64()
                                .ok_or_else(|| self.error(sub, UiExprValue))?,
                        ),
                        Expr::Const(_) => return Err(self.error(sub, UiExprValue)),
                        _ => PathPart::Dynamic,
                    };
                    let mut value = self.emit(sub, level)?;
                    if part == PathPart::Dynamic {
                        value = format!("i({value})"); // i18n-ignore: VM index guard
                    }
                    (part, value)
                }
                _ => unreachable!(),
            };
            path.push(part);
            write!(suffix, ",{key})").unwrap(); // i18n-ignore: VM subscript arguments
        }
        let prefix = "g(".repeat(path.len()); // i18n-ignore: VM subscript guard
        let Expr::Var(var) = base else {
            let inner = self.emit(base, depth)?;
            return Ok(format!("{prefix}{inner}{suffix}")); // i18n-ignore: VM path
        };
        let root = var.id;
        self.root(base, root)?;
        let first = path.first();
        match root {
            // i18n-ignore: lexical scope names
            "settings" => {
                let [PathPart::Field(key)] = path.as_slice() else {
                    return Err(self.error(base, UiSecret));
                };
                self.field(key, false, base)?;
            }
            // i18n-ignore: lexical scope names
            "local" | "props" if !matches!(first, Some(PathPart::Field(_))) => {
                return Err(self.error(base, UiExprValue));
            }
            // i18n-ignore: semantic theme scope
            "theme" => {
                let Some(PathPart::Field(field)) = first else {
                    return Err(self.error(base, UiExprValue));
                };
                // i18n-ignore: semantic theme fields
                if !matches!(field.as_str(), "mode" | "accent" | "levels")
                    || path.iter().any(|part| !matches!(part, PathPart::Field(_)))
                {
                    return Err(self.error(base, UiExprValue));
                }
            }
            _ => {}
        }
        let i = self.refs.len();
        self.refs.push(ExprRef {
            root: root.into(),
            path,
            range: self.start + base.span().start_offset as usize
                ..self.start + node.span().end_offset as usize,
            presence: false,
        });
        Ok(format!("{prefix}r[{i}]{suffix}")) // i18n-ignore: VM root slot and path
    }

    pub fn emit(&mut self, node: &Expr<'_>, depth: usize) -> Result<String, ExprError> {
        if depth > limits::AST_DEPTH {
            return Err(self.error(node, UiLimit));
        }
        let child = depth + 1;
        let site = self.start + node.span().start_offset as usize;
        let invalid = || ExprError::new(UiExprSyntax).at(site);
        match node {
            Expr::Var(_) | Expr::GetAttr(_) | Expr::GetItem(_) => self.access(node, depth),
            Expr::Const(c) => {
                if c.value.is_number() && vm::number(&c.value).is_err() {
                    return Err(self.error(node, UiExprValue));
                }
                Ok(self.constant(c.value.clone()))
            }
            Expr::Filter(f) => {
                let param = match f.name {
                    // i18n-ignore: filter names and formal parameters
                    "percent" => Some(("max", true)),
                    // i18n-ignore: filter names and formal parameters
                    "round" => Some(("digits", true)),
                    // i18n-ignore: filter names and formal parameters
                    "level" => Some(("thresholds", false)),
                    // i18n-ignore: filter names and formal parameters
                    "sort" => Some(("key", false)),
                    // i18n-ignore: filter names and formal parameters
                    "default" => Some(("v", false)),
                    "length" => None, // i18n-ignore: filter name
                    _ => return Err(self.error(node, UiExprFilter)),
                };
                let input = self.emit(f.expr.as_ref().ok_or_else(invalid)?, child)?;
                let arg = match (param, f.args.as_slice()) {
                    (None | Some((_, true)), []) => String::new(),
                    (Some(_), [CallArg::Pos(v)]) => self.emit(v, child)?,
                    (Some((name, _)), [CallArg::Kwarg(k, v)]) if name == *k => {
                        self.emit(v, child)?
                    }
                    _ => return Err(self.error(node, UiExprSyntax)),
                };
                Ok(format!("({input} | {}({arg}))", f.name)) // i18n-ignore: allow-listed VM filter
            }
            Expr::Call(c) => {
                let Expr::GetAttr(method) = &c.expr else {
                    return Err(self.error(node, UiExprCall));
                };
                if method.name != stringify!(has)
                    || !matches!(&method.expr, Expr::Var(v) if v.id == stringify!(settings))
                {
                    return Err(self.error(node, UiExprCall));
                }
                if depth + 2 > limits::AST_DEPTH {
                    return Err(self.error(node, UiLimit));
                }
                self.root(&method.expr, stringify!(settings))?;
                let [CallArg::Pos(Expr::Const(arg))] = c.args.as_slice() else {
                    return Err(self.error(node, UiSecret));
                };
                let key = arg
                    .value
                    .as_str()
                    .ok_or_else(|| self.error(node, UiSecret))?;
                self.field(key, true, node)?;
                let i = self.refs.len();
                self.refs.push(ExprRef {
                    root: stringify!(settings).into(),
                    path: vec![PathPart::Field(key.into())],
                    range: self.start + method.expr.span().start_offset as usize
                        ..self.start + node.span().end_offset as usize,
                    presence: true,
                });
                let key = self.constant(arg.value.clone());
                Ok(format!("r[{i}].has({key})")) // i18n-ignore: restricted settings method
            }
            Expr::IfExpr(e) => {
                let yes = self.emit(&e.true_expr, child)?;
                let test = self.emit(&e.test_expr, child)?;
                let no = self.emit(e.false_expr.as_ref().ok_or_else(invalid)?, child)?;
                Ok(format!("({yes} if d({test}) else {no})")) // i18n-ignore: VM conditional
            }
            Expr::UnaryOp(e) => {
                let v = self.emit(&e.expr, child)?;
                Ok(match e.op {
                    UnaryOpKind::Not => format!("(not d({v}))"), // i18n-ignore: VM logical operator
                    UnaryOpKind::Neg => format!("n(-n({v}))"),   // i18n-ignore: VM numeric guards
                })
            }
            Expr::BinOp(e) => {
                let l = self.emit(&e.left, child)?;
                let r = self.emit(&e.right, child)?;
                // Guard *both* operands before MiniJinja can repeat/concatenate a
                // sequence, and check the result even if the caller discards it.
                let op = match e.op {
                    Bin::ScAnd => return Ok(format!("(d({l}) and {r})")), // i18n-ignore: VM logical operator
                    Bin::ScOr => return Ok(format!("(d({l}) or {r})")), // i18n-ignore: VM logical operator
                    Bin::Add => "+",
                    Bin::Sub => "-",
                    Bin::Mul => "*",
                    Bin::Div => "/",
                    Bin::FloorDiv => "//",
                    Bin::Rem => "%",
                    Bin::Concat => return Ok(format!("join({l},{r})")), // i18n-ignore: VM bounded text join
                    Bin::Pow => "**",
                    op => {
                        let op = match op {
                            Bin::Eq => Cmp::Eq,
                            Bin::Ne => Cmp::Ne,
                            Bin::Lt => Cmp::Lt,
                            Bin::Lte => Cmp::Lte,
                            Bin::Gt => Cmp::Gt,
                            Bin::Gte => Cmp::Gte,
                            Bin::In => Cmp::In,
                            _ => unreachable!(),
                        };
                        // i18n-ignore: VM value guard
                        return Ok(compare(op, &format!("b({l})"), &format!("b({r})")));
                    }
                };
                Ok(format!("n(n({l}) {op} n({r}))")) // i18n-ignore: VM numeric guards
            }
            Expr::Compare(e) => {
                // A chain short-circuits and evaluates its middle operands
                // exactly once. Preserve that when we lower membership to a
                // checked function rather than MiniJinja's coercing operator.
                let slot = self.next_chain;
                self.next_chain += 1;
                // i18n-ignore: VM value guard
                let mut left = format!("b({})", self.emit(&e.expr, child)?);
                let mut pairs = Vec::with_capacity(e.ops.len());
                for (i, item) in e.ops.iter().enumerate() {
                    // i18n-ignore: VM value guard
                    let mut right = format!("b({})", self.emit(&item.expr, child)?);
                    if i + 1 < e.ops.len() {
                        right = format!("keep({slot},{right})"); // i18n-ignore: VM chain slot writer
                    }
                    pairs.push(compare(item.op, &left, &right));
                    left = format!("recall({slot})"); // i18n-ignore: VM chain slot reader
                }
                Ok(format!("({})", pairs.join(" and "))) // i18n-ignore: VM short circuit
            }
            Expr::List(l) => {
                let values = l
                    .items
                    .iter()
                    .map(|v| self.emit(v, child))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(format!("b([{}])", values.join(","))) // i18n-ignore: VM aggregate guard
            }
            Expr::Map(m) => {
                let mut keys = BTreeSet::new();
                let mut pairs = Vec::new();
                for (key, val) in m.keys.iter().zip(&m.values) {
                    let Expr::Const(c) = key else {
                        return Err(self.error(key, UiExprValue));
                    };
                    if !c.value.as_str().is_some_and(|decoded| keys.insert(decoded)) {
                        return Err(self.error(key, UiExprValue));
                    }
                    pairs.push(format!(
                        "{}:{}",
                        self.emit(key, child)?,
                        self.emit(val, child)?
                    ));
                }
                Ok(format!("b({{{}}})", pairs.join(","))) // i18n-ignore: VM aggregate guard
            }
            Expr::Slice(_) | Expr::Test(_) => Err(self.error(node, UiExprSyntax)),
        }
    }
}

fn compare(op: Cmp, l: &str, r: &str) -> String {
    let token = match op {
        Cmp::Eq => "==",
        Cmp::Ne => "!=",
        Cmp::Lt => "<",
        Cmp::Lte => "<=",
        Cmp::Gt => ">",
        Cmp::Gte => ">=",
        Cmp::In => return format!("member({l},{r})"), // i18n-ignore: VM membership guard
        Cmp::NotIn => return format!("(not member({l},{r}))"), // i18n-ignore: VM membership guard
    };
    format!("({l} {token} {r})") // i18n-ignore: compiler comparison syntax
}

/// One insertion, deletion or substitution on lexical identifiers.
fn close(a: &str, b: &str) -> bool {
    if a.len().abs_diff(b.len()) > 1 {
        return false;
    }
    let i = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a.as_bytes()[i..], &b.as_bytes()[i..]);
    a.get(1..) == Some(b) || b.get(1..) == Some(a) || a.get(1..) == b.get(1..)
}

pub(super) fn form(expr: &Expr<'_>) -> Form {
    use super::super::ArgType;
    use Form::{Literal, Type, Unknown};
    fn access(e: &Expr<'_>) -> bool {
        match e {
            Expr::Var(_) => true,
            Expr::GetAttr(a) => access(&a.expr),
            Expr::GetItem(i) => matches!(&i.subscript_expr, Expr::Const(_)) && access(&i.expr),
            _ => false,
        }
    }
    match expr {
        Expr::Const(c) => serde_json::to_value(&c.value).map_or(Unknown, Literal),
        e if access(e) => Form::Access,
        Expr::Compare(c)
            if c.ops.len() == 1
                && matches!(c.ops[0].op, Cmp::Eq)
                && access(&c.expr)
                && access(&c.ops[0].expr) =>
        {
            Form::PathEquality
        }
        Expr::Compare(_) | Expr::Call(_) => Type(ArgType::Bool),
        Expr::BinOp(b) => match b.op {
            Bin::Eq if access(&b.left) && access(&b.right) => Form::PathEquality,
            Bin::Eq | Bin::Ne | Bin::Gt | Bin::Gte | Bin::Lt | Bin::Lte | Bin::In => {
                Type(ArgType::Bool)
            }
            Bin::ScAnd | Bin::ScOr => Unknown,
            Bin::Concat => Type(ArgType::String),
            _ => Type(ArgType::Number),
        },
        Expr::UnaryOp(u) => match u.op {
            UnaryOpKind::Not => Type(ArgType::Bool),
            UnaryOpKind::Neg => match form(&u.expr) {
                Literal(v) if v.is_number() => Literal(Value::from(-v.as_f64().unwrap())),
                _ => Type(ArgType::Number),
            },
        },
        Expr::List(_) => Type(ArgType::Array),
        Expr::Map(_) => Type(ArgType::Object),
        Expr::Filter(f) => match f.name {
            stringify!(level) => Type(ArgType::String),
            stringify!(sort) => Type(ArgType::Array),
            stringify!(percent) | stringify!(round) | stringify!(length) => Type(ArgType::Number),
            _ => Unknown,
        },
        _ => Unknown,
    }
}
