//! Link component calls without ever expanding a component tree. Depth and
//! keyed selections are bottom-up facts, window and repeat scope top-down.
use super::*;

type Templates = BTreeMap<String, Template>;

/// Keep the graph even when a file fails to produce a template. A parsed
/// caller can identify a malformed callee by its file name; invalid XML
/// itself is never reparsed or scanned for speculative outgoing edges.
pub(super) struct CallPaths<'a> {
    components: BTreeMap<&'a str, BTreeSet<&'a str>>,
    windows: Vec<(&'a str, BTreeSet<&'a str>)>,
}

impl<'a> CallPaths<'a> {
    pub fn new(names: impl Iterator<Item = &'a str>) -> Self {
        Self {
            components: names.map(|name| (name, BTreeSet::new())).collect(),
            windows: vec![],
        }
    }

    pub fn note(&mut self, caller: &'a str, kind: WindowKind, root: &XNode) {
        fn gather<'a>(
            x: &XNode,
            components: &BTreeMap<&'a str, BTreeSet<&'a str>>,
            keys: &mut BTreeSet<&'a str>,
        ) {
            if element(&x.name).is_none()
                && root_element(&x.name).is_none()
                && let Some((&name, _)) = components.get_key_value(x.name.as_str())
            {
                keys.insert(name);
            }
            for child in &x.children {
                gather(child, components, keys);
            }
        }
        let mut keys = BTreeSet::new();
        for child in &root.children {
            gather(child, &self.components, &mut keys);
        }
        if kind == WindowKind::Component {
            self.components.insert(caller, keys);
        } else {
            self.windows.push((caller, keys));
        }
    }

    pub fn resolve(mut self) -> BTreeMap<String, Vec<String>> {
        let mut queue = self
            .windows
            .into_iter()
            .map(|(name, keys)| (keys, vec![name.to_owned()]))
            .collect::<std::collections::VecDeque<_>>();
        let mut paths = BTreeMap::new();
        while let Some((children, path)) = queue.pop_front() {
            for name in children {
                // Enqueue a component only once, not once per route to it.
                let Some(next) = self.components.remove(name) else {
                    continue;
                };
                let mut here = path.clone();
                here.push(name.to_owned());
                paths.insert([COMPONENTS, name, XML].concat(), here.clone());
                queue.push_back((next, here));
            }
        }
        paths
    }
}

fn calls<'a>(node: &'a TNode, edges: &mut BTreeMap<&'a str, &'a SourceSite>) {
    match &node.node {
        NodeKind::Call { component, .. } => {
            edges.entry(component).or_insert(&node.site);
        }
        NodeKind::El { children, .. } => {
            for child in children {
                calls(child, edges)
            }
        }
        NodeKind::If { branches } => {
            for (_, body) in branches {
                calls(body, edges)
            }
        }
        NodeKind::For { body, .. } => calls(body, edges),
    }
}

fn order(components: &Templates) -> Check<Vec<String>> {
    fn dfs<'a>(
        name: &'a str,
        components: &'a Templates,
        seen: &mut BTreeSet<&'a str>,
        active: &mut BTreeSet<&'a str>,
        out: &mut Vec<String>,
    ) -> Check<()> {
        if !seen.insert(name) {
            return Ok(());
        }
        active.insert(name);
        let mut edges = BTreeMap::new();
        calls(&components[name].root, &mut edges);
        for (next, site) in edges {
            if active.contains(next) {
                return Err(site.report(UiComponentCycle));
            }
            dfs(next, components, seen, active, out)?;
        }
        active.remove(name);
        out.push(name.into());
        Ok(())
    }
    let mut seen = BTreeSet::new();
    let mut active = BTreeSet::new();
    let mut out = vec![];
    for name in components.keys() {
        dfs(name, components, &mut seen, &mut active, &mut out)?;
    }
    Ok(out)
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Pick {
    ByKey {
        local: String,
        path: Vec<String>,
    },
    /// A detail row consumes a boolean component argument. The comparison
    /// itself might not be in scope until an outer caller supplies it.
    ThroughProp(Vec<String>),
}

impl Pick {
    fn path(&self) -> &[String] {
        match self {
            Self::ByKey { path, .. } | Self::ThroughProp(path) => path,
        }
    }

    fn from_expr(exprs: &Exprs, id: ExprId) -> Option<Self> {
        if let Some(path) = access(exprs, id) {
            return (path.first().is_some_and(|root| root == stringify!(props)) && path.len() >= 2)
                .then_some(Self::ThroughProp(path));
        }
        if !matches!(exprs.form(id), Form::PathEquality) {
            return None;
        }
        let [a, b] = exprs.references(id) else {
            return None;
        };
        let (a, b) = if a.root == stringify!(local) {
            (a, b)
        } else {
            (b, a)
        };
        if a.root != stringify!(local) || a.path.len() != 1 || b.root == stringify!(local) {
            return None;
        }
        Some(Self::ByKey {
            local: a.first_field()?.into(),
            path: fields(b)?,
        })
    }

    fn substitute(&self, exprs: &Exprs, id: ExprId, rest: &[String]) -> Option<Self> {
        if matches!(self, Self::ThroughProp(_)) && rest.is_empty() {
            return Self::from_expr(exprs, id);
        }
        let mut path = access(exprs, id)?;
        path.extend_from_slice(rest);
        match self {
            Self::ByKey { local, .. } => Some(Self::ByKey {
                local: local.clone(),
                path,
            }),
            Self::ThroughProp(_) if path[0] == stringify!(props) => Some(Self::ThroughProp(path)),
            Self::ThroughProp(_) => None,
        }
    }
}

fn fields(r: &ExprRef) -> Option<Vec<String>> {
    let mut parts = vec![r.root.clone()];
    for part in &r.path {
        let PathPart::Field(name) = part else {
            return None;
        };
        parts.push(name.clone());
    }
    Some(parts)
}

fn access(exprs: &Exprs, id: ExprId) -> Option<Vec<String>> {
    if !matches!(exprs.form(id), Form::Access) {
        return None;
    }
    fields(exprs.references(id).first()?)
}

#[derive(Default)]
struct Summary {
    depth: usize,
    picks: BTreeSet<Pick>,
}

impl Summary {
    fn merge(&mut self, child: Self) {
        self.depth = self.depth.max(child.depth);
        self.picks.extend(child.picks);
    }
}

struct Linker<'a> {
    exprs: &'a Exprs,
    linked: BTreeMap<String, Summary>,
    /// A branching graph can produce many different prop substitutions.
    /// Bound the aggregate work even when none of them reach a loop.
    remaining: usize,
}

impl Linker<'_> {
    fn summarize(&mut self, n: &mut TNode) -> Check<Summary> {
        let mut out = Summary::default();
        match &mut n.node {
            NodeKind::El {
                spec,
                children,
                props,
                ..
            } => {
                if spec.name == stringify!(detail)
                    && let Some((_, Prop::Expr(id))) =
                        props.iter().find(|(k, _)| *k == stringify!(selected))
                    && let Some(p) = Pick::from_expr(self.exprs, *id)
                {
                    out.picks.insert(p);
                }
                for child in children {
                    out.merge(self.summarize(child)?);
                }
            }
            NodeKind::If { branches } => {
                for (_, body) in branches {
                    out.merge(self.summarize(body)?);
                }
            }
            NodeKind::Call { component, props } => {
                let child = &self.linked[component];
                out.depth = child.depth;
                for p in &child.picks {
                    let [root, prop, rest @ ..] = p.path() else {
                        continue;
                    };
                    if root != stringify!(props) {
                        continue;
                    }
                    let Some((_, id)) = props.iter().find(|(name, _)| prop == name) else {
                        continue;
                    };
                    self.remaining = self
                        .remaining
                        .checked_sub(1)
                        .ok_or_else(|| n.site.report(UiLimit))?;
                    let Some(resolved) = p.substitute(self.exprs, *id, rest) else {
                        continue;
                    };
                    for s in resolved.path().iter().chain(match &resolved {
                        Pick::ByKey { local, .. } => Some(local),
                        Pick::ThroughProp(_) => None,
                    }) {
                        self.remaining = self
                            .remaining
                            .checked_sub(s.len())
                            .ok_or_else(|| n.site.report(UiLimit))?;
                    }
                    out.picks.insert(resolved);
                }
            }
            NodeKind::For {
                var,
                key,
                body,
                selection,
                ..
            } => {
                out = self.summarize(body)?;
                if let Some(path) = access(self.exprs, *key)
                    && path.first() == Some(var)
                {
                    let mut matches = out.picks.iter().filter_map(|p| match p {
                        Pick::ByKey { local, path: p } if p == &path => Some(local),
                        _ => None,
                    });
                    if let Some(local) = matches.next()
                        && matches.next().is_none()
                    {
                        *selection = Some(local.clone());
                    }
                }
                out.picks.retain(|p| p.path().first() != Some(var));
            }
        }
        out.depth = out
            .depth
            .checked_add(1)
            .filter(|&n| n <= limits::EXPANDED_DEPTH)
            .ok_or_else(|| n.site.report(UiLimit))?;
        Ok(out)
    }
}

struct Context<'a> {
    window: Option<&'a Template>,
    windows: &'a Templates,
    components: &'a Templates,
    exprs: &'a Exprs,
    path: Vec<String>,
    visited: BTreeSet<(&'a str, bool)>,
}

impl<'a> Context<'a> {
    fn error(&self, site: &SourceSite, kind: DiagKind) -> Report {
        Report {
            component_path: self.path.clone(),
            ..site.report(kind)
        }
    }

    fn accepts(&self, key: &str, test: impl Fn(&LocalDecl) -> bool) -> bool {
        // An unreferenced component must still refer to declared fields.
        // Once reachable, every actual caller must satisfy its dependencies.
        let check = |w: &Template| w.local.iter().any(|d| d.key == key && test(d));
        match self.window {
            Some(w) => check(w),
            None => self.windows.values().any(check),
        }
    }

    fn template(&mut self, t: &'a Template, repeated: bool) -> Check<()> {
        for (key, site) in &t.local_uses.referenced {
            if !self.accepts(key, |_| true) {
                return Err(self.error(site, UiUndeclaredLocal));
            }
        }
        for check in &t.local_uses.typed {
            if !self.accepts(&check.key, |d| check.expected.accepts(d.ty.scalar())) {
                return Err(self.error(&check.site, check.kind));
            }
        }
        self.visit(&t.root, repeated)
    }

    fn visit(&mut self, n: &'a TNode, repeated: bool) -> Check<()> {
        match &n.node {
            NodeKind::Call { component, .. } => {
                if self.visited.insert((component, repeated)) {
                    self.path.push(component.clone());
                    self.template(&self.components[component], repeated)?;
                    self.path.pop();
                }
            }
            NodeKind::If { branches } => {
                for (_, body) in branches {
                    self.visit(body, repeated)?;
                }
            }
            NodeKind::For {
                body, selection, ..
            } => {
                self.visit(body, true)?;
                if let Some(key) = selection
                    && !self.accepts(key, |d| d.ty.scalar() == PropType::String)
                {
                    return Err(self.error(n.attr_site(stringify!(key)), UiLocalType));
                }
            }
            NodeKind::El {
                spec,
                props,
                events,
                binding,
                children,
            } => {
                if repeated && spec.attrs.iter().any(|a| a.bind) {
                    return Err(self.error(&n.site, UiRepeatedInput));
                }
                if self.window.is_some_and(|t| t.kind == WindowKind::Settings)
                    && let Some((event, _)) = events.iter().find(|(_, h)| h.effect.is_some())
                {
                    return Err(self.error(n.attr_site(event), UiSettingsEffect));
                }
                if let Some(b) = binding {
                    if !self.accepts(&b.key, |_| true) {
                        return Err(self.error(&b.site, UiUndeclaredLocal));
                    }
                    let compatible = |d: &LocalDecl| {
                        if !properties::control(spec, props, Some(&d.init), self.exprs) {
                            return false;
                        }
                        if matches!(d.ty, LocalType::Enum(_))
                            && spec.group == PropertyGroup::Choices
                        {
                            let values = props.iter().find(|(k, _)| *k == stringify!(values));
                            let Some((_, Prop::Lit(Value::Array(choices)))) = values else {
                                return false;
                            };
                            return choices.iter().all(|v| d.ty.accepts(v));
                        }
                        true
                    };
                    if !self.accepts(&b.key, compatible) {
                        return Err(self.error(&b.site, UiBinding));
                    }
                }
                for child in children {
                    self.visit(child, repeated)?;
                }
            }
        }
        Ok(())
    }
}

pub(super) fn link(
    windows: &mut Templates,
    components: &mut Templates,
    exprs: &Exprs,
) -> Check<()> {
    let mut linker = Linker {
        exprs,
        linked: BTreeMap::new(),
        remaining: limits::UI_TOTAL,
    };
    for name in order(components)? {
        let component = components.get_mut(&name).unwrap();
        let mut summary = linker.summarize(&mut component.root)?;
        summary
            .picks
            .retain(|p| p.path().len() >= 2 && p.path()[0] == stringify!(props));
        linker.linked.insert(name, summary);
    }
    for window in windows.values_mut() {
        linker.summarize(&mut window.root)?;
    }
    let mut c = Context {
        window: None,
        windows,
        components,
        exprs,
        path: vec![],
        visited: BTreeSet::new(),
    };
    let mut reached = BTreeSet::new();
    for (name, t) in windows.iter() {
        c.window = Some(t);
        c.path = vec![name.clone()];
        c.visited.clear();
        c.template(t, false)?;
        reached.extend(c.visited.iter().map(|(name, _)| *name));
    }
    c.window = None;
    c.visited.clear();
    for (name, t) in components.iter() {
        if !reached.contains(name.as_str()) && c.visited.insert((name, false)) {
            c.path = vec![name.clone()];
            c.template(t, false)?;
        }
    }
    Ok(())
}
