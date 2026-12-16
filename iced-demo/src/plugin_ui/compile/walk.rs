use super::*;

impl Compiler<'_, '_> {
    pub(super) fn err(&self, a: &XAttr, kind: DiagKind) -> Report {
        self.source.site(a.range.clone()).report(kind)
    }

    pub(super) fn node_err(&self, x: &XNode, kind: DiagKind) -> Report {
        self.source.site(x.range.clone()).report(kind)
    }

    fn keep(&mut self, a: &XAttr, id: ExprId, json: bool) -> Check<ExprId> {
        let part = |range| {
            if json {
                self.source.site(a.range.clone())
            } else {
                self.source.part(a, range)
            }
        };
        for r in self.exprs.references(id) {
            match r.root.as_str() {
                stringify!(props) => {
                    let key = r.first_field();
                    let Some((_, ty)) = self
                        .props
                        .iter()
                        .find(|(name, _)| Some(name.as_str()) == key)
                    else {
                        return Err(part(r.range.clone()).report(UiPropUnknown));
                    };
                    if r.path.len() > 1 && !matches!(ty, PropType::Object | PropType::Array) {
                        return Err(part(r.range.clone()).report(UiPropType));
                    }
                }
                stringify!(local) => {
                    let Some(key) = r.first_field() else {
                        return Err(self.err(a, UiUndeclaredLocal));
                    };
                    if r.path.len() > 1 {
                        return Err(part(r.range.clone()).report(UiLocalType));
                    }
                    self.local_uses
                        .referenced
                        .entry(key.into())
                        .or_insert_with(|| part(r.range.clone()));
                }
                stringify!(data) if !(self.schema)(&r.path) => {
                    return Err(part(r.range.clone()).report(UiDataPath));
                }
                _ => {}
            }
        }
        let span = self.exprs.span(id).unwrap_or(0..a.value.len());
        self.expr_sites.insert(id, part(span));
        Ok(id)
    }

    pub(super) fn expression(&mut self, a: &XAttr) -> Check<ExprId> {
        self.compile_part(a, &a.value, Some(0))
    }

    /// JSON argument strings have their own escape layer: in that case use
    /// the original XML argument attribute as the diagnostic span.
    pub(super) fn compile_part(
        &mut self,
        a: &XAttr,
        s: &str,
        start: Option<usize>,
    ) -> Check<ExprId> {
        let roots = self.roots.iter().map(String::as_str).collect::<Vec<_>>();
        let id = self
            .exprs
            .compile_at(s, &roots, start.unwrap_or(0))
            .map_err(|mut e| {
                if start.is_none() {
                    e.offset = None;
                }
                self.source.error(a, e)
            })?;
        self.keep(a, id, start.is_none())
    }

    pub(super) fn handler(&mut self, a: &XAttr) -> Check<Handler> {
        let roots = self.roots.iter().map(String::as_str).collect::<Vec<_>>();
        let h = parse_handler(&a.value, self.exprs, &roots).map_err(|e| self.source.error(a, e))?;
        for ((key, id), range) in h.assigns.iter().zip(&h.assign_ranges) {
            self.local_uses
                .referenced
                .entry(key.clone())
                .or_insert_with(|| self.source.part(a, range.clone()));
            self.keep(a, *id, false)?;
        }
        match &h.effect {
            Some(EffectSpec::Action { id, args }) => {
                if !valid_action_id(id) {
                    return Err(self.err(a, UiActionId));
                }
                for id in args {
                    self.keep(a, *id, false)?;
                }
            }
            Some(EffectSpec::Open { window })
                if !self.files.manifest.ui.windows.contains_key(window) =>
            {
                return Err(self.err(a, UiOpenTarget));
            }
            _ => {}
        }
        Ok(h)
    }

    /// Only statically known facts are checked here. A field in dynamic data
    /// or a loop item is type-checked by the renderer at its exact use site.
    pub(super) fn known(&self, id: ExprId) -> Option<PropType> {
        Some(match self.exprs.form(id) {
            Form::Type(ty) => *ty,
            Form::Literal(value) => match value {
                Value::String(_) => PropType::String,
                Value::Number(_) => PropType::Number,
                Value::Bool(_) => PropType::Bool,
                Value::Null => PropType::Null,
                Value::Array(_) => PropType::Array,
                Value::Object(_) => PropType::Object,
            },
            Form::PathEquality => PropType::Bool,
            Form::Access => {
                let r = self.exprs.references(id).first()?;
                if r.path.len() != 1 {
                    return None;
                }
                let name = r.first_field()?;
                match r.root.as_str() {
                    stringify!(props) => self.props.iter().find(|(k, _)| k == name)?.1,
                    stringify!(local) => self.local.iter().find(|l| l.key == name)?.ty.scalar(),
                    stringify!(settings) => match &self
                        .files
                        .manifest
                        .fields
                        .iter()
                        .find(|f| f.key == name)?
                        .kind
                    {
                        FieldKind::Bool => PropType::Bool,
                        FieldKind::Int | FieldKind::Float => PropType::Number,
                        FieldKind::Text | FieldKind::Enum(_) => PropType::String,
                        FieldKind::Secret => return None,
                    },
                    _ => return None,
                }
            }
            Form::Unknown => return None,
        })
    }

    pub(super) fn require_type(
        &mut self,
        id: ExprId,
        expected: Expected,
        a: &XAttr,
        kind: DiagKind,
    ) -> Check<()> {
        if let Some(known) = self.known(id) {
            if !expected.accepts(known) {
                return Err(self.err(a, kind));
            }
        } else if matches!(self.exprs.form(id), Form::Access)
            && let [r] = self.exprs.references(id)
            && r.root == stringify!(local)
            && let Some(key) = r.first_field()
        {
            // No local declaration is available while compiling a reusable
            // component. Preserve the use site, not a guessed type.
            self.local_uses.typed.push(LocalCheck {
                key: key.into(),
                expected,
                kind,
                site: self.expr_sites[&id].clone(),
            });
        }
        Ok(())
    }

    fn call(&mut self, x: &XNode) -> Check<NodeKind> {
        let Some(signature) = self.signatures.get(x.name.as_str()) else {
            let kind = if x.name.contains('-') || x.attrs.iter().any(|a| a.name.starts_with(PROP)) {
                UiComponentUnknown
            } else {
                UiUnknownElement
            };
            return Err(self.node_err(x, kind));
        };
        if !x.children.is_empty() {
            return Err(self.node_err(x, UiChildren));
        }
        let mut props = vec![];
        for a in &x.attrs {
            if DIRECTIVES.contains(&a.name.as_str()) {
                continue;
            }
            let key = a
                .name
                .strip_prefix(PROP)
                .ok_or_else(|| self.err(a, UiUnknownAttribute))?;
            let (_, expected) = signature
                .iter()
                .find(|(name, _)| key == name)
                .ok_or_else(|| self.err(a, UiPropUnknown))?;
            let id = self.expression(a)?;
            self.require_type(id, Expected::Exactly(*expected), a, UiPropType)?;
            props.push((key.to_owned(), id));
        }
        if props.len() != signature.len() {
            return Err(self.node_err(x, UiPropMissing));
        }
        Ok(NodeKind::Call {
            component: x.name.clone(),
            props,
        })
    }

    fn wrap(&self, x: &XNode, node: NodeKind) -> TNode {
        let attrs = x
            .attrs
            .iter()
            .map(|a| (a.name.clone(), self.source.site(a.range.clone())))
            .collect();
        TNode {
            site: self.source.site(x.range.clone()),
            attrs,
            node,
        }
    }

    fn plain(&mut self, x: &XNode) -> Check<TNode> {
        let node = match element(&x.name) {
            Some(spec) if spec.reserved => return Err(self.node_err(x, UiReserved)),
            Some(spec) => self.element(x, spec)?,
            None => self.call(x)?,
        };
        Ok(self.wrap(x, node))
    }

    fn repeated(&mut self, x: &XNode, a: &XAttr) -> Check<TNode> {
        let Some(key) = x
            .attr(stringify!(key))
            .filter(|k| !k.value.trim().is_empty())
        else {
            return Err(self.err(a, UiForWithoutKey));
        };
        let invalid = || self.err(a, UiForSyntax);
        let (var, rest) = a
            .value
            .trim_start()
            .split_once(char::is_whitespace)
            .ok_or_else(invalid)?;
        let (keyword, list) = rest
            .trim_start()
            .split_once(char::is_whitespace)
            .ok_or_else(invalid)?;
        let list = list.trim_start();
        if !decl::ident(var) || keyword != stringify!(in) || list.trim().is_empty() {
            return Err(invalid());
        }
        if decl::reserved(var)
            || self.roots.iter().any(|v| v == var)
            || self.props.iter().any(|(name, _)| name == var)
        {
            return Err(self.err(a, UiShadowedRoot));
        }
        let list = self.compile_part(a, list, Some(a.value.len() - list.len()))?;
        self.require_type(list, Expected::Exactly(PropType::Array), a, UiForSyntax)?;
        self.roots.push(var.into());
        let key_id = self.expression(key)?;
        self.require_type(key_id, Expected::Exactly(PropType::String), key, UiKey)?;
        if matches!(self.exprs.form(key_id), Form::Literal(Value::String(s)) if s.is_empty()) {
            return Err(self.err(key, UiKey));
        }
        let body = Box::new(self.plain(x)?);
        self.roots.pop();
        Ok(self.wrap(
            x,
            NodeKind::For {
                var: var.into(),
                list,
                key: key_id,
                body,
                selection: None,
            },
        ))
    }

    fn child(&mut self, x: &XNode, children: &mut Vec<TNode>) -> Check<()> {
        let branches = x
            .attrs
            .iter()
            .filter(|a| matches!(a.name.as_str(), stringify!(if) | ELSE_IF | stringify!(else)))
            .collect::<Vec<_>>();
        if let Some(a) = x.attr(stringify!(for)) {
            if !branches.is_empty() {
                return Err(self.err(a, UiIfAndFor));
            }
            children.push(self.repeated(x, a)?);
            return Ok(());
        }
        if let Some(a) = x.attr(stringify!(key)) {
            return Err(self.err(a, UiKey));
        }
        match branches.as_slice() {
            [] => children.push(self.plain(x)?),
            [a] if a.name == stringify!(if) => {
                let test = self.expression(a)?;
                let body = self.plain(x)?;
                children.push(self.wrap(
                    x,
                    NodeKind::If {
                        branches: vec![(Some(test), body)],
                    },
                ));
            }
            [a] => {
                let Some(TNode {
                    node: NodeKind::If { branches },
                    ..
                }) = children.last_mut()
                else {
                    return Err(self.err(a, UiElse));
                };
                if branches.last().is_some_and(|(test, _)| test.is_none()) {
                    return Err(self.err(a, UiElse));
                }
                let test = if a.name == ELSE_IF {
                    Some(self.expression(a)?)
                } else if a.value == stringify!(true) {
                    None
                } else {
                    return Err(self.err(a, UiElse));
                };
                branches.push((test, self.plain(x)?));
            }
            _ => return Err(self.node_err(x, UiElse)),
        }
        Ok(())
    }

    pub(super) fn children(&mut self, x: &XNode, spec: &ElementSpec) -> Check<Vec<TNode>> {
        // XSD cardinality is on source elements, not the folded IR. In
        // particular a scroll cannot take two children as if/else siblings.
        if !spec.accepts_count(x.children.len()) {
            return Err(self.node_err(x, UiChildren));
        }
        let mut children = vec![];
        for (i, child) in x.children.iter().enumerate() {
            if !spec.accepts_child(&child.name) {
                let kind = if element(&child.name).is_some_and(|e| e.reserved) {
                    UiReserved
                } else {
                    UiChildren
                };
                return Err(self.node_err(child, kind));
            }
            self.source.path.push(i as u32);
            self.child(child, &mut children)?;
            self.source.path.pop();
        }
        Ok(children)
    }

    pub(super) fn body(mut self, x: &XNode) -> Check<(TNode, LocalUses)> {
        let mut body = self.children(
            x,
            root_element(&x.name).ok_or_else(|| self.node_err(x, UiRoot))?,
        )?;
        Ok((body.remove(0), self.local_uses))
    }
}
