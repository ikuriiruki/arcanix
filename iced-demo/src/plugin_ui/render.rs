//! Expand a compiled template to a worker-owned tree. No widgets, handles,
//! localisation or actions here. A failed render discards the entire tree.
use super::{Settings, expr::Evaluated, settings::BytesLeft, *};
use crate::theme::DiagKind::{self, *};
use serde_json::{Map, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

type Result<T> = std::result::Result<T, Report>;
const VALUE: &str = stringify!(value);
const TEXT: &str = stringify!(text);

pub struct Scope<'a> {
    pub snapshot: &'a Snapshot,
    pub local: &'a Value,
    pub settings: &'a Settings,
    pub theme: &'a Value,
}

impl Template {
    pub fn initial_local(&self) -> Value {
        Value::Object(
            self.local
                .iter()
                .map(|d| (d.key.clone(), d.init.clone()))
                .collect(),
        )
    }
}

#[derive(Debug)]
pub enum View {
    Ready(VNode),
    Stale(VNode),
    Loading(VNode),
    Error(Report),
}

impl View {
    pub(super) fn belongs_to(&self, t: &Template) -> bool {
        self.root()
            .and_then(|n| n.receipt.as_ref())
            .is_some_and(|r| r.template == t.identity)
    }

    pub fn root(&self) -> Option<&VNode> {
        match self {
            Self::Ready(n) | Self::Stale(n) | Self::Loading(n) => Some(n),
            Self::Error(_) => None,
        }
    }

    /// Includes empty repetitions, so the model can also reconcile removal
    /// of the last row. Each id includes enclosing keys, not array positions.
    pub fn collections(&self) -> &[Collection] {
        self.root()
            .and_then(|n| n.receipt.as_ref())
            .map_or(&[], |r| r.collections.as_slice())
    }

    /// Take once per UI pass. Literal/evaluated text (including input strings)
    /// is already paid for. Debit all formatted labels, options, numbers,
    /// times and other generated text against this single continuation.
    pub fn localisation_budget(&self) -> RenderBudget {
        self.root()
            .and_then(|n| n.receipt.as_ref())
            .map_or_else(|| RenderBudget::limited(0), |r| r.budget.continuation())
    }
}

#[derive(Debug)]
struct Receipt {
    template: Identity,
    collections: Vec<Collection>,
    budget: RenderBudget,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FocusKey {
    pub path: Vec<u32>,
    pub keys: Vec<String>,
}

#[derive(Debug)]
pub struct Collection {
    pub id: FocusKey,
    pub selection: Option<String>,
    pub keys: Vec<String>,
}

#[derive(Debug)]
pub struct VNode {
    pub el: &'static str,
    pub props: BTreeMap<&'static str, Value>,
    pub text: Option<VText>,
    /// Additional named text slots (title, secondary, label, caption).
    pub slots: BTreeMap<&'static str, VText>,
    pub events: Vec<(&'static str, HandlerRef)>,
    pub binding: Option<Binding>,
    pub id: FocusKey,
    /// Only the root of a repeated row carries the key; every descendant's
    /// FocusKey includes the complete chain.
    pub key: Option<String>,
    pub children: Vec<VNode>,
    pub site: SourceSite,
    receipt: Option<Box<Receipt>>,
}

impl VNode {
    fn new(el: &'static str, site: SourceSite, id: FocusKey) -> Self {
        Self {
            el,
            props: BTreeMap::new(),
            text: None,
            slots: BTreeMap::new(),
            events: vec![],
            binding: None,
            id,
            key: None,
            children: vec![],
            site,
            receipt: None,
        }
    }

    pub fn label(&self, name: &str) -> Option<&VText> {
        if name == TEXT {
            self.text.as_ref()
        } else {
            self.slots.get(name)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum VText {
    Lit(String),
    /// On a time element the UI adds the implicit, formatted $time.
    Id {
        id: String,
        args: Vec<(String, Value)>,
    },
}

#[derive(Clone, Debug)]
pub struct HandlerRef {
    /// Clones refer to this expansion only, even after a same-key refresh.
    pub(super) identity: Identity,
    pub element: FocusKey,
    pub template: String,
    pub event: &'static str,
    /// Source offset within the declaring template, not an iteration index.
    pub handler_id: u32,
    pub captures: Captures,
    pub site: SourceSite,
}

impl HandlerRef {
    /// Resolve against the accepted package, without copying handler bodies
    /// into every row. The model must still verify epoch and live identity.
    pub fn resolve<'a>(&self, pkg: &'a Package) -> Option<&'a Handler> {
        let templates = if self.site.component_path.len() == 1 {
            &pkg.windows
        } else {
            &pkg.components
        };
        self.find(&templates.get(&self.template)?.root)
    }

    fn find<'a>(&self, n: &'a TNode) -> Option<&'a Handler> {
        match &n.node {
            NodeKind::El {
                events, children, ..
            } => {
                if !self.site.path.starts_with(&n.site.path) {
                    return None;
                }
                if self.site.path == n.site.path {
                    let site = n.attr_site(self.event);
                    if site.file != self.site.file || site.range.start != self.handler_id as usize {
                        return None;
                    }
                    return events
                        .iter()
                        .find(|(e, _)| *e == self.event)
                        .map(|(_, h)| h);
                }
                children.iter().find_map(|child| self.find(child))
            }
            NodeKind::If { branches } => branches.iter().find_map(|(_, b)| self.find(b)),
            NodeKind::For { body, .. } => self.find(body),
            NodeKind::Call { .. } => None,
        }
    }
}

/// A persistent lexical chain. One shared binding per iteration or call,
/// never a snapshot, settings, theme, local state or copied handler program.
#[derive(Clone, Default)]
pub struct Captures(Option<Arc<Capture>>);

// Don't print an entire shared data subtree for every referring event.
impl std::fmt::Debug for Captures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct(stringify!(Captures)).finish_non_exhaustive()
    }
}

struct Capture {
    parent: Captures,
    name: String,
    value: Value,
    bytes: usize,
}

impl Captures {
    /// Restore only the lexical bindings, on top of current model roots.
    pub fn bind(
        &self,
        ctx: &mut EvalContext<'_>,
        budget: &mut RenderBudget,
    ) -> std::result::Result<(), ExprError> {
        if let Some(c) = &self.0 {
            c.parent.bind(ctx, budget)?;
            budget.charge(1 + c.bytes.div_ceil(32) as u64)?;
            ctx.bind(&c.name, &c.value)?;
        }
        Ok(())
    }
}

/// Effective source/call path and lexical bindings for one expansion.
struct Frame<'a> {
    ctx: EvalContext<'a>,
    captures: Captures,
    path: Arc<[String]>,
    prefix: Vec<u32>,
}

impl Frame<'_> {
    fn site(&self, s: &SourceSite) -> SourceSite {
        SourceSite {
            component_path: self.path.clone(),
            ..s.clone()
        }
    }

    fn error(&self, s: &SourceSite, kind: DiagKind) -> Report {
        self.site(s).report(kind)
    }
}

/// No partial children can escape if any expansion fails. Keys are checked
/// across *all* repetitions contributing rows to this same parent.
#[derive(Default)]
struct Siblings {
    nodes: Vec<VNode>,
    seen: BTreeSet<String>,
}

struct Renderer<'a> {
    pkg: &'a Package,
    local: &'a Value,
    base: EvalContext<'a>,
    keys: Vec<String>,
    receipt: Receipt,
}

pub fn render(pkg: &Package, window: &str, scope: &Scope<'_>) -> View {
    render_snapshot(pkg, window, scope, false)
}

pub(super) fn render_fixture(pkg: &Package, window: &str, scope: &Scope<'_>) -> View {
    render_snapshot(pkg, window, scope, true)
}

fn render_snapshot(pkg: &Package, window: &str, scope: &Scope<'_>, fixture: bool) -> View {
    let Some(t) = pkg.windows.get(window) else {
        return View::Error(Report::new(UiRoot, manifest::MANIFEST_FILE));
    };
    let site = &t.root.site;
    let data = match scope.snapshot {
        Snapshot::Loading => {
            return View::Loading(VNode::new(
                stringify!(skeleton),
                site.clone(),
                FocusKey::default(),
            ));
        }
        Snapshot::Error => return View::Error(site.report(UiUnavailable)),
        Snapshot::Ready(v) | Snapshot::Stale(v) => v,
    };
    // EvalContext validates the snapshot once here, not once per expression.
    let mut budget = RenderBudget::default();
    let mut base = match EvalContext::roots(data, scope.local, scope.settings, scope.theme, |n| {
        budget.charge(1 + n.div_ceil(32) as u64)
    }) {
        Ok(base) => base,
        Err(e) => return View::Error(site.report(e.kind)),
    };
    if fixture {
        base.observe_fixture();
    }
    let renderer = Renderer {
        pkg,
        local: scope.local,
        base,
        keys: vec![],
        receipt: Receipt {
            template: t.identity.clone(),
            budget,
            collections: vec![],
        },
    };
    match renderer.finish(&t.root) {
        Ok(root) if matches!(scope.snapshot, Snapshot::Stale(_)) => View::Stale(root),
        Ok(root) => View::Ready(root),
        Err(r) => View::Error(r),
    }
}

// Count encoded payload, including escaped characters, without constructing
// another JSON buffer. Only checked VM results and bounded literals enter.
fn bytes(value: &Value) -> Option<usize> {
    let mut left = BytesLeft(limits::DATA_TOTAL);
    serde_json::to_writer(&mut left, value).ok()?;
    Some(limits::DATA_TOTAL - left.0)
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(v) => *v,
        Value::Number(v) => v.as_f64().is_some_and(|n| n != 0.0),
        Value::String(v) => !v.is_empty(),
        Value::Array(v) => !v.is_empty(),
        Value::Object(v) => !v.is_empty(),
    }
}

/// After per-property validation, identify the operand that makes the
/// control invalid. When the failure is shared by two inputs, point at the
/// element instead of assigning blame to the first evaluated property.
fn failed_control_attr(
    n: &VNode,
    spec: &ElementSpec,
    authored: &[(&str, Prop)],
) -> Option<&'static str> {
    if spec.group != PropertyGroup::Slider {
        return Some(VALUE);
    }
    const MIN: &str = stringify!(min);
    const MAX: &str = stringify!(max);
    let num = |key| n.props.get(key)?.as_f64();
    let (min, max, value) = (num(MIN)?, num(MAX)?, num(VALUE)?);
    if min >= max || !(max - min).is_finite() {
        return None;
    }
    let bound = if value < min {
        MIN
    } else if value > max {
        MAX
    } else {
        return None;
    };
    if n.binding.is_some() {
        return Some(VALUE);
    }
    let evaluated = |key| {
        authored
            .iter()
            .any(|(name, p)| *name == key && matches!(p, Prop::Expr(_)))
    };
    match (evaluated(VALUE), evaluated(bound)) {
        (true, false) => Some(VALUE),
        (false, true) => Some(bound),
        _ => None,
    }
}

impl<'a> Renderer<'a> {
    fn finish(mut self, root: &TNode) -> Result<VNode> {
        let frame = Frame {
            ctx: self
                .base
                .fork(&mut self.receipt.budget)
                .map_err(|e| root.site.report(e.kind))?,
            captures: Captures::default(),
            path: root.site.component_path.clone(),
            prefix: vec![],
        };
        let mut out = Siblings::default();
        self.walk(&frame, root, &mut out, 1, false)?;
        let mut node = if out.nodes.len() == 1 && out.nodes[0].key.is_none() {
            out.nodes.pop().unwrap()
        } else {
            // A conditional/repeated document root still needs one host.
            self.receipt
                .budget
                .expand(1)
                .map_err(|e| root.site.report(e.kind))?;
            let mut n = VNode::new(stringify!(column), root.site.clone(), FocusKey::default());
            n.children = out.nodes;
            n
        };
        node.receipt = Some(Box::new(self.receipt));
        Ok(node)
    }

    fn eval(&mut self, f: &Frame<'_>, id: ExprId) -> Result<Value> {
        self.eval_value(f, id).map(|result| result.json)
    }

    fn eval_value(&mut self, f: &Frame<'_>, id: ExprId) -> Result<Evaluated> {
        self.pkg
            .exprs
            .eval_value(id, &f.ctx, &mut self.receipt.budget)
            .map_err(|e| {
                let mut report = f.error(&self.pkg.expr_sites[&id], e.kind);
                if e.fixture_missing {
                    report.severity = Severity::Observation;
                }
                report
            })
    }

    fn retain(&mut self, f: &Frame<'_>, site: &SourceSite, n: usize) -> Result<()> {
        self.receipt
            .budget
            .retain(n)
            .map_err(|e| f.error(site, e.kind))
    }

    fn retain_value(&mut self, f: &Frame<'_>, site: &SourceSite, v: &Value) -> Result<()> {
        self.retain(f, site, bytes(v).ok_or_else(|| f.error(site, UiBudget))?)
    }

    fn identity(&mut self, f: &Frame<'_>, site: &SourceSite) -> Result<FocusKey> {
        let path_len = f
            .prefix
            .len()
            .checked_add(site.path.len())
            .filter(|&n| n <= limits::EXPANDED_DEPTH)
            .ok_or_else(|| f.error(site, UiBudget))?;
        self.receipt
            .budget
            .charge(1 + path_len.div_ceil(8) as u64)
            .map_err(|e| f.error(site, e.kind))?;
        for key in &self.keys {
            self.receipt
                .budget
                .retain(key.len())
                .map_err(|e| f.error(site, e.kind))?;
        }
        Ok(FocusKey {
            path: f.prefix.iter().chain(site.path.iter()).copied().collect(),
            keys: self.keys.clone(),
        })
    }

    fn node(&mut self, f: &Frame<'_>, t: &TNode, el: &'static str, row: bool) -> Result<VNode> {
        let id = self.identity(f, &t.site)?;
        let mut n = VNode::new(el, f.site(&t.site), id);
        if row && let Some(key) = n.id.keys.last() {
            self.retain(f, &t.site, key.len())?;
            n.key = Some(key.clone());
        }
        Ok(n)
    }

    fn walk(
        &mut self,
        f: &Frame<'a>,
        t: &TNode,
        out: &mut Siblings,
        depth: usize,
        row: bool,
    ) -> Result<()> {
        self.receipt
            .budget
            .expand(depth)
            .map_err(|e| f.error(&t.site, e.kind))?;
        match &t.node {
            NodeKind::If { branches } => {
                for (test, body) in branches {
                    if let Some(id) = test
                        && !truthy(&self.eval(f, *id)?)
                    {
                        continue;
                    }
                    return self.walk(f, body, out, depth + 1, row);
                }
            }
            NodeKind::For { .. } if row => {
                // A component whose own root repeats still has one stable
                // outer row in its caller's list, even when its list is empty.
                let mut n = self.node(f, t, stringify!(column), true)?;
                let mut children = Siblings::default();
                self.repeat(f, t, &mut children, depth)?;
                n.children = children.nodes;
                out.nodes.push(n);
            }
            NodeKind::For { .. } => self.repeat(f, t, out, depth)?,
            NodeKind::Call { component, props } => {
                let template = &self.pkg.components[component];
                let child = self.call(f, t, component, template, props)?;
                self.walk(&child, &template.root, out, depth + 1, row)?;
            }
            NodeKind::El {
                spec,
                props,
                events,
                binding,
                children,
            } => {
                let mut n = self.node(f, t, spec.canonical, row)?;
                self.properties(f, t, &mut n, spec, props, binding.as_ref())?;
                for (event, _) in events {
                    let site = t.attr_site(event);
                    let name = f.path.last().ok_or_else(|| f.error(site, UiRoot))?;
                    self.retain(f, site, name.len())?;
                    let h = HandlerRef {
                        identity: Identity::default(),
                        element: self.identity(f, site)?,
                        template: name.clone(),
                        handler_id: u32::try_from(site.range.start)
                            .map_err(|_| f.error(site, UiLimit))?,
                        event,
                        captures: f.captures.clone(),
                        site: f.site(site),
                    };
                    n.events.push((*event, h));
                }
                let mut body = Siblings::default();
                for child in children {
                    self.walk(f, child, &mut body, depth + 1, false)?;
                }
                if !spec.accepts_count(body.nodes.len()) {
                    return Err(f.error(&t.site, UiChildren));
                }
                n.children = body.nodes;
                out.nodes.push(n);
            }
        }
        Ok(())
    }

    fn repeat(&mut self, f: &Frame<'a>, t: &TNode, out: &mut Siblings, depth: usize) -> Result<()> {
        let NodeKind::For {
            var,
            list,
            key,
            body,
            selection,
        } = &t.node
        else {
            unreachable!()
        };
        let Evaluated { json, vm } = self.eval_value(f, *list)?;
        let Value::Array(values) = json else {
            return Err(f.error(&self.pkg.expr_sites[list], UiForSyntax));
        };
        let rows = vm
            .try_iter()
            .map_err(|_| f.error(&self.pkg.expr_sites[list], UiForSyntax))?;
        let site = &self.pkg.expr_sites[key];
        if let Some(name) = selection {
            self.retain(f, site, name.len())?;
        }
        let id = self.identity(f, &t.site)?;
        let index = self.receipt.collections.len();
        self.receipt.collections.push(Collection {
            id,
            selection: selection.clone(),
            keys: vec![],
        });
        for (json, vm) in values.into_iter().zip(rows) {
            self.receipt
                .budget
                .charge(1)
                .map_err(|e| f.error(&t.site, e.kind))?;
            self.retain_value(f, &t.site, &json)?;
            let child = self.overlay(f, &t.site, var, Evaluated { json, vm }, None)?;
            // A missing value used as a key is an identity violation, even
            // when the missing field comes from a fixture.
            let key_value = self.eval(&child, *key).map_err(|mut report| {
                report.severity = Severity::Error;
                report
            })?;
            let Value::String(key) = key_value else {
                return Err(f.error(site, UiKey));
            };
            if key.is_empty() || out.seen.contains(&key) {
                return Err(f.error(site, UiKey));
            }
            self.retain(f, site, key.len())?;
            out.seen.insert(key.clone());
            self.keys.push(key);
            let before = out.nodes.len();
            self.walk(&child, body, out, depth + 1, true)?;
            let key = self.keys.pop().unwrap();
            if out.nodes.len() != before {
                self.receipt.collections[index].keys.push(key);
            }
        }
        Ok(())
    }

    fn call(
        &mut self,
        f: &Frame<'a>,
        t: &TNode,
        name: &str,
        template: &Template,
        args: &[(String, ExprId)],
    ) -> Result<Frame<'a>> {
        let mut props = Map::new();
        let mut vm_props = Vec::with_capacity(args.len());
        for (key, id) in args {
            let site = &self.pkg.expr_sites[id];
            let Evaluated { json, vm } = self.eval_value(f, *id)?;
            if !template
                .props
                .iter()
                .any(|(k, ty)| k == key && ty.accepts(&json))
            {
                return Err(f.error(site, UiPropType));
            }
            // Bound the aggregate before inserting each value, not just
            // after materialising a potentially large component argument map.
            self.retain(f, site, key.len())?;
            self.retain_value(f, site, &json)?;
            props.insert(key.clone(), json);
            vm_props.push((key.as_str(), vm));
        }
        self.overlay(
            f,
            &t.site,
            stringify!(props),
            Evaluated {
                json: Value::Object(props),
                vm: vm_props.into_iter().collect(),
            },
            Some(name),
        )
    }

    /// The payload was debited before reaching this point. Only loop frames
    /// inherit lexical bindings. A call always begins from the window roots.
    fn overlay(
        &mut self,
        f: &Frame<'a>,
        site: &SourceSite,
        name: &str,
        Evaluated { json, vm }: Evaluated,
        component: Option<&str>,
    ) -> Result<Frame<'a>> {
        let size = bytes(&json)
            .and_then(|n| n.checked_add(name.len()))
            .ok_or_else(|| f.error(site, UiBudget))?;
        self.retain(f, site, name.len())?;
        let (base, parent, path, prefix) = if let Some(component) = component {
            let prefix_len = f
                .prefix
                .len()
                .checked_add(site.path.len())
                .filter(|&n| n <= limits::EXPANDED_DEPTH)
                .ok_or_else(|| f.error(site, UiBudget))?;
            for part in f.path.iter().map(String::as_str).chain([component]) {
                self.receipt
                    .budget
                    .charge(1 + part.len().div_ceil(32) as u64)
                    .map_err(|e| f.error(site, e.kind))?;
            }
            self.receipt
                .budget
                .charge(1 + prefix_len.div_ceil(8) as u64)
                .map_err(|e| f.error(site, e.kind))?;
            let mut path = f.path.to_vec();
            path.push(component.to_owned());
            let prefix = f.prefix.iter().chain(site.path.iter()).copied().collect();
            (&self.base, Captures::default(), Arc::from(path), prefix)
        } else {
            self.receipt
                .budget
                .charge(1 + f.prefix.len().div_ceil(8) as u64)
                .map_err(|e| f.error(site, e.kind))?;
            (&f.ctx, f.captures.clone(), f.path.clone(), f.prefix.clone())
        };
        let mut ctx = base
            .fork(&mut self.receipt.budget)
            .map_err(|e| f.error(site, e.kind))?;
        ctx.bind_evaluated(name, &json, vm)
            .map_err(|e| f.error(site, e.kind))?;
        let captures = Captures(Some(Arc::new(Capture {
            parent,
            name: name.into(),
            value: json,
            bytes: size,
        })));
        Ok(Frame {
            ctx,
            captures,
            path,
            prefix,
        })
    }

    fn properties(
        &mut self,
        f: &Frame<'_>,
        t: &TNode,
        n: &mut VNode,
        spec: &ElementSpec,
        props: &[(&'static str, Prop)],
        binding: Option<&Binding>,
    ) -> Result<()> {
        for &(name, ref p) in props {
            self.receipt
                .budget
                .charge(1)
                .map_err(|e| f.error(&t.site, e.kind))?;
            let site = t.attr_site(name);
            let value = match p {
                Prop::Text(src) => {
                    let label = self.label(f, site, src)?;
                    if name == TEXT {
                        n.text = Some(label);
                    } else {
                        n.slots.insert(name, label);
                    }
                    continue;
                }
                Prop::Lit(v) => {
                    self.retain_value(f, site, v)?;
                    v.clone()
                }
                Prop::Expr(id) => {
                    let v = self.eval(f, *id)?;
                    self.retain_value(f, site, &v)?;
                    v
                }
            };
            let slot = spec
                .attr(name)
                .ok_or_else(|| f.error(site, UiUnknownAttribute))?;
            match slot.ty {
                AttrType::Icon | AttrType::Image | AttrType::Path => {
                    let literal = matches!(p, Prop::Lit(_));
                    if !value
                        .as_str()
                        .is_some_and(|s| slot.accepts_asset(&self.pkg.images, s, literal))
                    {
                        return Err(f.error(site, UiAsset));
                    }
                }
                _ if !slot.accepts_value(&value) => return Err(f.error(site, UiAttributeType)),
                _ => {}
            }
            n.props.insert(name, value);
        }
        if let Some(b) = binding {
            let v = self
                .local
                .get(&b.key)
                .ok_or_else(|| f.error(&b.site, UiBinding))?;
            self.retain(f, &b.site, b.key.len())?;
            self.retain_value(f, &b.site, v)?;
            n.binding = Some(Binding {
                key: b.key.clone(),
                site: f.site(&b.site),
            });
            n.props.insert(VALUE, v.clone());
        }
        if let Some(v) = n.props.get(VALUE) {
            if !spec.accepts_control_value(v, |name| n.props.get(name)) {
                let kind = if binding.is_some() {
                    UiBinding
                } else {
                    UiAttributeType
                };
                let site =
                    failed_control_attr(n, spec, props).map_or(&t.site, |attr| t.attr_site(attr));
                return Err(f.error(site, kind));
            }
            if spec.group == PropertyGroup::Input
                && let Some(s) = v.as_str()
            {
                self.receipt
                    .budget
                    .text(s.len())
                    .map_err(|e| f.error(t.attr_site(VALUE), e.kind))?;
            }
        }
        Ok(())
    }

    fn label(&mut self, f: &Frame<'_>, site: &SourceSite, src: &TextSrc) -> Result<VText> {
        match src {
            TextSrc::Lit(text) => {
                self.receipt
                    .budget
                    .text(text.len())
                    .map_err(|e| f.error(site, e.kind))?;
                Ok(VText::Lit(text.clone()))
            }
            TextSrc::Expr(id) => {
                let Value::String(text) = self.eval(f, *id)? else {
                    return Err(f.error(site, UiAttributeType));
                };
                self.receipt
                    .budget
                    .text(text.len())
                    .map_err(|e| f.error(site, e.kind))?;
                Ok(VText::Lit(text))
            }
            TextSrc::Id { id, args } => {
                // IDs and args are retained data, not the output. The UI
                // charges the actual translation after formatting.
                self.retain(f, site, id.len())?;
                let mut values = vec![];
                for (key, expr) in args {
                    let source = &self.pkg.expr_sites[expr];
                    let value = self.eval(f, *expr)?;
                    if !value.is_string() && !value.as_f64().is_some_and(f64::is_finite) {
                        return Err(f.error(source, UiFluentArgs));
                    }
                    self.retain(f, source, key.len())?;
                    self.retain_value(f, source, &value)?;
                    values.push((key.clone(), value));
                }
                Ok(VText::Id {
                    id: id.clone(),
                    args: values,
                })
            }
        }
    }
}
