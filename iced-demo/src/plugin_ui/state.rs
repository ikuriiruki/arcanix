//! Model-side input dispatch. The host supplies real input phases and tags
//! them with the epoch of their source view. No plugin code or RPC runs here.
use super::{Settings, fixtures::checked_data_size, *};
use crate::theme::DiagKind::*;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

const CLICK: &str = stringify!(click);

/// Each compilation creates distinct template identities, even for an
/// in-place package reload that did not bump its manifest version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Epoch {
    template: Identity,
    pub generation: u64,
    pub instance: u64,
    pub revision: u64,
}

impl Epoch {
    pub fn new(t: &Template, generation: u64, instance: u64, revision: u64) -> Self {
        Self {
            template: t.identity.clone(),
            generation,
            instance,
            revision,
        }
    }

    pub(super) fn same_window(&self, other: &Self) -> bool {
        self.template == other.template && self.instance == other.instance
    }

    pub(super) fn same_data(&self, other: &Self) -> bool {
        self.same_window(other) && self.revision == other.revision
    }
}

pub struct RunContext<'a> {
    pub epoch: &'a Epoch,
    pub snapshot: &'a Snapshot,
    pub settings: &'a Settings,
    pub theme: &'a Value,
    pub actions: &'a ActionTable,
}

#[derive(Debug, PartialEq)]
pub enum Effect {
    Action {
        id: String,
        args: Vec<Value>,
        row: Option<String>,
        revision: u64,
    },
    Open {
        window: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Activation {
    Pointer,
    Enter,
    Space,
}

struct Press {
    source: Activation,
    element: FocusKey,
    handler: Identity,
    epoch: Epoch,
}

/// Not constructible or cloneable by callers. A successful release creates
/// a grant for just that press; the model remembers at most one live nonce.
pub struct Gesture {
    press: Press,
    nonce: Identity,
}

struct Input {
    binding: Binding,
    spec: &'static ElementSpec,
    props: BTreeMap<&'static str, Value>,
}

struct Target {
    handler: Option<HandlerRef>,
    input: Option<Input>,
    number: Option<f64>,
}

#[derive(Default)]
struct Active {
    targets: BTreeMap<FocusKey, Target>,
    order: Vec<FocusKey>,
    keys: BTreeMap<FocusKey, u64>,
}

impl Active {
    /// Keep a numeric id only for a currently visible logical node, not for
    /// its slot in the tree. Never recycle a departed id for another node.
    fn collect(&mut self, n: &VNode, old: &Self, next: &mut u64) -> Option<()> {
        if self.keys.len() >= limits::EXPANDED_NODES {
            return None;
        }
        let key = match old.keys.get(&n.id) {
            Some(&key) => key,
            None => {
                *next = next.checked_add(1)?;
                *next
            }
        };
        if self.keys.insert(n.id.clone(), key).is_some() {
            return None;
        }
        if n.props
            .get(stringify!(enabled))
            .is_none_or(|v| v.as_bool() == Some(true))
            && (!n.events.is_empty() || n.binding.is_some())
        {
            let spec = registry::element(n.el)?;
            let handler = match n.events.as_slice() {
                [] => None,
                [(event, h)]
                    if *event == h.event && h.element == n.id && spec.events.contains(event) =>
                {
                    Some(h.clone())
                }
                _ => return None,
            };
            let input = n.binding.as_ref().map(|b| Input {
                binding: b.clone(),
                spec,
                props: n.props.clone(),
            });
            let number = (n.el == stringify!(input)
                && n.props.get(stringify!(type)).and_then(Value::as_str)
                    == Some(stringify!(number)))
            .then(|| n.props.get(stringify!(value)).and_then(Value::as_f64))
            .flatten();
            self.order.push(n.id.clone());
            self.targets.insert(
                n.id.clone(),
                Target {
                    handler,
                    input,
                    number,
                },
            );
        }
        for child in &n.children {
            self.collect(child, old, next)?;
        }
        Some(())
    }
}

struct Rows {
    local: String,
    keys: Vec<String>,
}

pub struct WindowState {
    pub local: Value,
    pub focus: Option<FocusKey>,
    pub revision: u64,
    template: Identity,
    site: SourceSite,
    types: BTreeMap<String, LocalType>,
    epoch: Option<Epoch>,
    active: Active,
    needs_render: bool,
    next_key: u64,
    lists: BTreeMap<FocusKey, Rows>,
    armed: Option<Press>,
    pending: Option<Identity>,
}

impl WindowState {
    pub fn new(t: &Template) -> Self {
        Self {
            local: t.initial_local(),
            focus: None,
            revision: 0,
            template: t.identity.clone(),
            site: t.root.site.clone(),
            types: t
                .local
                .iter()
                .map(|d| (d.key.clone(), d.ty.clone()))
                .collect(),
            epoch: None,
            active: Active::default(),
            needs_render: false,
            next_key: 0,
            lists: BTreeMap::new(),
            armed: None,
            pending: None,
        }
    }

    pub fn epoch(&self) -> Option<&Epoch> {
        self.epoch.as_ref()
    }

    /// Captures and the active control order were invalidated. Required
    /// even if a change handler restored the pre-edit local value.
    pub fn needs_render(&self) -> bool {
        self.needs_render
    }

    pub fn iced_key(&self, id: &FocusKey) -> Option<u64> {
        self.active.keys.get(id).copied()
    }

    pub fn handler(&self, id: &FocusKey) -> Option<HandlerRef> {
        self.active.targets.get(id)?.handler.clone()
    }

    fn current(&self, epoch: &Epoch) -> bool {
        self.epoch() == Some(epoch) && self.revision == epoch.revision
    }

    /// Accept a completed render for this logical window. Returns true if
    /// selection changed: render again with the new locals before enabling
    /// input. The host drops superseded jobs before calling this method.
    pub fn on_data(&mut self, pkg: &Package, window: &str, view: &View, epoch: Epoch) -> bool {
        let Some(t) = pkg.windows.get(window) else {
            return false;
        };
        if t.identity != self.template
            || epoch.template != self.template
            || self.epoch().is_some_and(|old| {
                epoch.instance != old.instance
                    || (epoch.generation, epoch.revision) < (old.generation, old.revision)
            })
        {
            return false;
        }
        let mut active = Active::default();
        let mut next_key = self.next_key;
        let mut changed = false;
        if let View::Ready(root) | View::Stale(root) = view {
            if !view.belongs_to(t) || active.collect(root, &self.active, &mut next_key).is_none() {
                return false;
            }
            changed = self.reconcile(view.collections());
        }
        // Loading/error disables dispatch but is not evidence that the rows
        // were removed. Keep the last known list order across that gap.
        self.cancel();
        self.next_key = next_key;
        self.revision = epoch.revision;
        self.epoch = Some(epoch);
        self.active = active;
        self.needs_render = false;
        self.focus = self
            .focus
            .take()
            .filter(|id| self.active.targets.contains_key(id));
        if changed {
            self.invalidate();
        }
        changed
    }

    /// Only compiler-linked selections participate. Several nested lists
    /// can share a local; a key still visible in any of them wins. Otherwise
    /// successors must come from the very same list and its *prior* order.
    fn reconcile(&mut self, collections: &[Collection]) -> bool {
        let mut next = BTreeMap::new();
        let mut live = BTreeSet::new();
        let mut replacements = BTreeMap::new();
        for c in collections {
            let Some(name) = &c.selection else { continue };
            next.insert(
                c.id.clone(),
                Rows {
                    local: name.clone(),
                    keys: c.keys.clone(),
                },
            );
            let Some(selected) = self.local.get(name).and_then(Value::as_str) else {
                continue;
            };
            if c.keys.iter().any(|k| k == selected) {
                live.insert(name);
                continue;
            }
            let candidate = replacements.entry(name).or_insert(Value::Null);
            let Some(previous) = self.lists.get(&c.id).filter(|r| r.local == *name) else {
                continue;
            };
            let Some(at) = previous.keys.iter().position(|k| k == selected) else {
                continue;
            };
            let keys = c.keys.iter().collect::<BTreeSet<_>>();
            if candidate.is_null()
                && let Some(key) = previous.keys[at + 1..].iter().find(|k| keys.contains(*k))
            {
                let v = Value::String(key.clone());
                if self.types.get(name).is_some_and(|ty| ty.accepts(&v)) {
                    *candidate = v;
                }
            }
        }
        // A whole repeated parent may disappear along with its inner list.
        for (id, rows) in &self.lists {
            if !next.contains_key(id)
                && self
                    .local
                    .get(&rows.local)
                    .and_then(Value::as_str)
                    .is_some_and(|selected| rows.keys.iter().any(|k| k == selected))
            {
                replacements.entry(&rows.local).or_insert(Value::Null);
            }
        }
        replacements.retain(|name, _| !live.contains(name));
        for (name, value) in &mut replacements {
            self.local[*name] = value.take();
        }
        if !replacements.is_empty() && check_data(&self.local).is_err() {
            for name in replacements.keys() {
                self.local[*name] = Value::Null;
            }
        }
        let changed = !replacements.is_empty();
        self.lists = next;
        changed
    }

    /// Keep numeric addresses and focus for reconciliation; captures and
    /// enabled flags must be refreshed after a local mutation.
    fn invalidate(&mut self) {
        self.cancel();
        self.needs_render = true;
        self.active.targets.clear();
        self.active.order.clear();
    }

    pub fn cancel(&mut self) {
        self.armed = None;
        self.pending = None;
    }

    pub fn blur(&mut self) {
        self.cancel();
        self.focus = None;
    }

    pub fn set_focus(&mut self, id: &FocusKey, epoch: &Epoch) -> bool {
        if !self.current(epoch) || !self.active.targets.contains_key(id) {
            return false;
        }
        if self.focus.as_ref() != Some(id) {
            self.cancel();
            self.focus = Some(id.clone());
        }
        true
    }

    /// Tab order comes from the current view, never structural-map sorting.
    pub fn focus_next(&mut self, reverse: bool) {
        self.cancel();
        let order = &self.active.order;
        let pos = order.iter().position(|k| Some(k) == self.focus.as_ref());
        self.focus = if reverse {
            pos.and_then(|i| i.checked_sub(1))
                .and_then(|i| order.get(i))
                .or_else(|| order.last())
        } else {
            pos.and_then(|i| order.get(i + 1)).or_else(|| order.first())
        }
        .cloned();
    }

    /// Call only on a real pointer or keyboard down, not on a button's
    /// completion callback. A repeated key-down must not re-arm anything.
    pub fn press(
        &mut self,
        id: &FocusKey,
        epoch: &Epoch,
        source: Activation,
        repeat: bool,
    ) -> bool {
        if repeat || !self.current(epoch) {
            return false;
        }
        self.cancel();
        if source != Activation::Pointer && self.focus.as_ref() != Some(id) {
            return false;
        }
        let Some(h) = self
            .active
            .targets
            .get(id)
            .and_then(|t| t.handler.as_ref())
            .filter(|h| h.event == CLICK)
        else {
            return false;
        };
        self.focus = Some(id.clone());
        self.armed = Some(Press {
            source,
            element: id.clone(),
            handler: h.identity.clone(),
            epoch: epoch.clone(),
        });
        true
    }

    pub fn release(&mut self, id: &FocusKey, epoch: &Epoch, source: Activation) -> Option<Gesture> {
        if !self.current(epoch) {
            return None;
        }
        // A non-matching release in this epoch still ends the press.
        let press = self.armed.take()?;
        let h = self.active.targets.get(id)?.handler.as_ref()?;
        if self.focus.as_ref() != Some(id) || source != press.source || !press.matches(h, epoch) {
            return None;
        }
        let nonce = Identity::default();
        self.pending = Some(nonce.clone());
        Some(Gesture { press, nonce })
    }

    /// Input only changes the validated bound local. It never grants or
    /// carries a click, even when the element has a change handler.
    pub fn input(&mut self, id: &FocusKey, value: Value, epoch: &Epoch) -> Result<(), Report> {
        self.apply_input(id, value, epoch, None)
    }

    pub(super) fn accepts_event(&self, pkg: &Package, epoch: &Epoch) -> bool {
        self.current(epoch)
            && self
                .site
                .component_path
                .first()
                .and_then(|name| pkg.windows.get(name))
                .is_some_and(|t| t.identity == self.template)
    }

    pub(super) fn interactive(&self, id: &FocusKey) -> bool {
        self.active.targets.contains_key(id)
    }

    pub(super) fn numeric_input(&self, id: &FocusKey) -> Option<(Option<&str>, f64)> {
        let target = self.active.targets.get(id)?;
        Some((
            target
                .input
                .as_ref()
                .map(|input| input.binding.key.as_str()),
            target.number?,
        ))
    }

    /// The UI may receive a binding, an event, or both. Commit the edit and
    /// any local-only handler atomically; input never creates a grant.
    pub(super) fn edit(
        &mut self,
        id: &FocusKey,
        value: Value,
        pkg: &Package,
        cx: &RunContext<'_>,
    ) -> Result<(), Report> {
        if !self.current(cx.epoch) || !self.interactive(id) {
            return Ok(());
        }
        if self.active.targets[id].input.is_some() {
            return self.apply_input(id, value, cx.epoch, Some((pkg, cx)));
        }
        if let Some(h) = self.handler(id)
            && h.event != CLICK
        {
            self.set_focus(id, cx.epoch);
            self.run(pkg, &h, None, cx)?;
        }
        Ok(())
    }

    fn apply_input(
        &mut self,
        id: &FocusKey,
        value: Value,
        epoch: &Epoch,
        change: Option<(&Package, &RunContext<'_>)>,
    ) -> Result<(), Report> {
        if !self.current(epoch) {
            return Err(self.site.report(UiBinding));
        }
        self.cancel();
        let Some(input) = self.active.targets.get(id).and_then(|t| t.input.as_ref()) else {
            return Err(self.site.report(UiBinding));
        };
        let Binding { key, site } = &input.binding;
        if !self.types.get(key).is_some_and(|ty| ty.accepts(&value))
            || !input
                .spec
                .accepts_control_value(&value, |k| input.props.get(k))
        {
            return Err(site.report(UiBinding));
        }
        let key = key.clone();
        let slot = self
            .local
            .get_mut(&key)
            .ok_or_else(|| site.report(UiBinding))?;
        let old = std::mem::replace(slot, value);
        if check_data(&self.local).is_err() {
            self.local[&key] = old;
            return Err(site.report(UiLimit));
        }
        if let Some((pkg, cx)) = change
            && let Some(h) = self.handler(id)
            && h.event != CLICK
            && let Err(error) = self.run(pkg, &h, None, cx)
        {
            self.local[&key] = old;
            return Err(error);
        }
        self.focus = Some(id.clone());
        if self.local[&key] != old {
            self.invalidate();
        }
        Ok(())
    }

    /// A stale message is ignored, never downgraded to a local-only call.
    /// A valid dispatch explicitly *without* a grant may commit assignments.
    pub fn run(
        &mut self,
        pkg: &Package,
        h: &HandlerRef,
        gesture: Option<Gesture>,
        cx: &RunContext<'_>,
    ) -> Result<Option<Effect>, Report> {
        if !self.current(cx.epoch) {
            return Ok(None);
        }
        let Some(active) = self
            .active
            .targets
            .get(&h.element)
            .and_then(|t| t.handler.as_ref())
        else {
            return Ok(None);
        };
        let Some(t) = self
            .site
            .component_path
            .first()
            .and_then(|name| pkg.windows.get(name))
        else {
            return Ok(None);
        };
        if t.identity != self.template
            || active.identity != h.identity
            || active.event != h.event
            || active.handler_id != h.handler_id
            || active.template != h.template
        {
            return Ok(None);
        }
        if let Some(g) = &gesture
            && (&g.press.epoch != cx.epoch || self.pending.as_ref() != Some(&g.nonce))
        {
            return Ok(None);
        }
        let (Snapshot::Ready(data) | Snapshot::Stale(data)) = cx.snapshot else {
            return Ok(None);
        };
        // Never trust the caller's copy of captures, sites or program ids.
        let Some(handler) = active.resolve(pkg) else {
            return Ok(None);
        };
        // Only a current dispatch consumes the grant, even if its handler
        // does not match that grant or its evaluation later fails.
        self.pending = None;
        self.armed = None;
        if let Some(g) = &gesture
            && (!g.press.matches(active, cx.epoch) || self.focus.as_ref() != Some(&active.element))
        {
            return Ok(None);
        }
        if handler.effect.is_some() && t.kind == WindowKind::Settings {
            return Err(active.site.report(UiSettingsEffect));
        }
        let (local, effect) = evaluate(pkg, active, handler, cx, data, &self.types, &self.local)?;
        if self.local != local {
            self.local = local;
            self.invalidate();
        }
        Ok(gesture.and(effect))
    }
}

impl Press {
    fn matches(&self, h: &HandlerRef, epoch: &Epoch) -> bool {
        &self.epoch == epoch
            && self.element == h.element
            && h.event == CLICK
            && self.handler == h.identity
    }
}

/// The copy and every evaluated intermediate share one work/retention
/// allowance. The caller publishes nothing until this entire function succeeds.
fn evaluate(
    pkg: &Package,
    h: &HandlerRef,
    handler: &Handler,
    cx: &RunContext<'_>,
    data: &Value,
    types: &BTreeMap<String, LocalType>,
    local: &Value,
) -> Result<(Value, Option<Effect>), Report> {
    let report = |e: ExprError| h.site.report(e.kind);
    let at = |id: ExprId, kind| {
        let site = pkg.expr_sites.get(&id).unwrap_or(&h.site);
        Report {
            component_path: h.site.component_path.to_vec(),
            ..site.report(kind)
        }
    };
    let mut budget = RenderBudget::default();
    let mut ctx = EvalContext::roots(data, local, cx.settings, cx.theme, |bytes| {
        budget.charge(1 + bytes.div_ceil(32) as u64)
    })
    .map_err(report)?;
    h.captures.bind(&mut ctx, &mut budget).map_err(report)?;
    let size = checked_data_size(local).map_err(|_| h.site.report(UiLimit))?;
    budget.retain(size).map_err(report)?;
    let mut next = local.clone();
    for (name, id) in &handler.assigns {
        let value = pkg
            .exprs
            .eval(*id, &ctx, &mut budget)
            .map_err(|e| at(*id, e.kind))?;
        let ty = types.get(name).ok_or_else(|| at(*id, UiUndeclaredLocal))?;
        if !ty.accepts(&value) {
            return Err(at(*id, UiLocalType));
        }
        *next
            .get_mut(name)
            .ok_or_else(|| at(*id, UiUndeclaredLocal))? = value;
        let size = checked_data_size(&next).map_err(|_| at(*id, UiLimit))?;
        budget
            .charge(1 + size.div_ceil(32) as u64)
            .map_err(report)?;
        ctx.bind(stringify!(local), &next).map_err(report)?;
    }
    let effect = match &handler.effect {
        None => None,
        Some(EffectSpec::Open { window }) => {
            if !pkg.manifest.ui.windows.contains_key(window)
                || !pkg
                    .windows
                    .get(window)
                    .is_some_and(|t| t.kind == WindowKind::Window)
            {
                return Err(h.site.report(UiOpenTarget));
            }
            Some(Effect::Open {
                window: window.clone(),
            })
        }
        Some(EffectSpec::Action { id, args }) => {
            let schema = cx
                .actions
                .get(id)
                .ok_or_else(|| h.site.report(UiActionUnavailable))?;
            if args.len() != schema.len() {
                return Err(h.site.report(UiActionArgs));
            }
            let mut values = Vec::new();
            for (&expr, ty) in args.iter().zip(schema) {
                let v = pkg
                    .exprs
                    .eval(expr, &ctx, &mut budget)
                    .map_err(|e| at(expr, e.kind))?;
                if !ty.accepts(&v) {
                    return Err(at(expr, UiActionArgs));
                }
                let size = checked_data_size(&v).map_err(|_| at(expr, UiLimit))?;
                budget.retain(size).map_err(report)?;
                values.push(v);
            }
            let payload = Value::Array(values);
            check_data(&payload).map_err(|_| h.site.report(UiLimit))?;
            let Value::Array(args) = payload else {
                unreachable!()
            };
            Some(Effect::Action {
                id: id.clone(),
                args,
                row: h.element.keys.last().cloned(),
                revision: cx.epoch.revision,
            })
        }
    };
    Ok((next, effect))
}
