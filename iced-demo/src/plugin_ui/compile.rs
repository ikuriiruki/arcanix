//! Compile bounded XML to immutable templates. Declarations are collected
//! first, then all bodies (including unreachable branches); only the linker
//! resolves caller-dependent constraints. No expressions are evaluated here.
mod decl;
mod graph;
mod properties;
mod sites;
mod walk;

use super::{expr::Form, *};
use crate::theme::DiagKind::{self, *};
use serde_json::Value;
use sites::Source;
pub use sites::SourceSite;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::Arc,
};

type Check<T> = Result<T, Report>;
type Props = Vec<(&'static str, Prop)>;
type Signature = Vec<(String, PropType)>;
type SchemaCheck<'a> = dyn Fn(&[PathPart]) -> bool + 'a;
const ROOTS_ALL: &[&str] = &[
    stringify!(data),
    stringify!(local),
    stringify!(settings),
    stringify!(theme),
    stringify!(props),
];
const COMPONENTS: &str = "ui/components/"; // i18n-ignore: package layout
const XML: &str = ".xml"; // i18n-ignore: template extension
const LOCAL_TYPES: &str = "local-types"; // i18n-ignore: root declaration
const EXPR: &str = "expr-"; // i18n-ignore: expression attribute prefix
const ON: &str = "on-"; // i18n-ignore: event attribute prefix
const PROP: &str = "prop-"; // i18n-ignore: call argument prefix
const BIND: &str = "bind-"; // i18n-ignore: control binding prefix
const ELSE_IF: &str = "else-if"; // i18n-ignore: branch directive
const ID: &str = "-id"; // i18n-ignore: Fluent property suffix
const ARGS: &str = "-args"; // i18n-ignore: Fluent argument suffix

pub struct Package {
    pub manifest: super::Manifest,
    pub windows: BTreeMap<String, Template>,
    pub components: BTreeMap<String, Template>,
    pub strings: PluginStrings,
    pub exprs: Exprs,
    pub fixtures: BTreeMap<String, Fixture>,
    pub images: ImageTable,
    pub expr_sites: HashMap<ExprId, SourceSite>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowKind {
    Popup,
    Window,
    Settings,
    Component,
}

impl WindowKind {
    fn name(self) -> &'static str {
        match self {
            Self::Popup => stringify!(popup),
            Self::Window => stringify!(window),
            Self::Settings => stringify!(settings),
            Self::Component => stringify!(component),
        }
    }
}

#[derive(Debug)]
pub struct Template {
    /// Unique to this compiled window, including its package revision.
    pub(super) identity: Identity,
    pub kind: WindowKind,
    pub root: TNode,
    pub local: Vec<LocalDecl>,
    pub props: Signature,
    /// Window-local dependencies, checked for every caller at link time.
    local_uses: LocalUses,
}

/// Facts about reads in component bodies. A component is checked only once,
/// but the required declarations must hold for each of its calling windows.
#[derive(Debug, Default)]
struct LocalUses {
    referenced: BTreeMap<String, SourceSite>,
    typed: Vec<LocalCheck>,
}

#[derive(Debug)]
struct LocalCheck {
    key: String,
    expected: Expected,
    kind: DiagKind,
    site: SourceSite,
}

#[derive(Clone, Copy, Debug)]
enum Expected {
    Exactly(PropType),
    Fluent,
}

impl Expected {
    fn accepts(self, ty: PropType) -> bool {
        match self {
            Self::Exactly(expected) => ty == expected,
            Self::Fluent => matches!(ty, PropType::Number | PropType::String),
        }
    }
}

pub type PropType = ArgType;

#[derive(Debug)]
pub struct LocalDecl {
    pub key: String,
    pub ty: LocalType,
    pub init: Value,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LocalType {
    String,
    Number,
    Bool,
    Enum(Vec<String>),
}

impl LocalType {
    pub fn accepts(&self, value: &Value) -> bool {
        match self {
            Self::Bool => value.is_boolean(),
            Self::Number => value.as_f64().is_some_and(f64::is_finite),
            Self::String => value
                .as_str()
                .is_some_and(|s| s.len() <= limits::DATA_STRING),
            Self::Enum(choices) => value
                .as_str()
                .is_some_and(|v| choices.iter().any(|c| c == v)),
        }
    }
    fn scalar(&self) -> PropType {
        match self {
            Self::String | Self::Enum(_) => PropType::String,
            Self::Number => PropType::Number,
            Self::Bool => PropType::Bool,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Binding {
    pub key: String,
    pub site: SourceSite,
}

#[derive(Debug)]
pub struct TNode {
    pub site: SourceSite,
    /// Original XML names; never store the raw source or a handler string.
    pub attrs: BTreeMap<String, SourceSite>,
    pub node: NodeKind,
}

impl TNode {
    pub fn attr_site(&self, name: &str) -> &SourceSite {
        self.attrs
            .get(name)
            .or_else(|| self.attrs.get(&[EXPR, name].concat()))
            .or_else(|| self.attrs.get(&[name, ID].concat()))
            .or_else(|| self.attrs.get(&[BIND, name].concat()))
            .or_else(|| self.attrs.get(&[ON, name].concat()))
            .or_else(|| self.attrs.get(&[PROP, name].concat()))
            .unwrap_or(&self.site)
    }
}

#[derive(Debug)]
pub enum NodeKind {
    El {
        spec: &'static ElementSpec,
        props: Props,
        events: Vec<(&'static str, Handler)>,
        binding: Option<Binding>,
        children: Vec<TNode>,
    },
    If {
        branches: Vec<(Option<ExprId>, TNode)>,
    },
    For {
        var: String,
        list: ExprId,
        key: ExprId,
        body: Box<TNode>,
        /// Local string compared to this exact key in a detail row,
        /// after substitution through component arguments.
        selection: Option<String>,
    },
    Call {
        component: String,
        props: Vec<(String, ExprId)>,
    },
}

#[derive(Debug)]
pub enum Prop {
    Lit(Value),
    Expr(ExprId),
    Text(TextSrc),
}

#[derive(Debug)]
pub enum TextSrc {
    Lit(String),
    Id {
        id: String,
        args: Vec<(String, ExprId)>,
    },
    Expr(ExprId),
}

pub fn compile(files: PackageFiles) -> (Option<Package>, Vec<Report>) {
    compile_with_schema(files, &|_| true)
}

/// Optional declared data path checker. The preview format supplies fixtures,
/// not a schema: absence in one fixture cannot invalidate another branch.
/// A checker can resolve the static prefix up to a dynamic subscript.
pub fn compile_with_schema(
    mut files: PackageFiles,
    schema: &SchemaCheck<'_>,
) -> (Option<Package>, Vec<Report>) {
    let mut reports = std::mem::take(&mut files.reports);
    // The loader normally guarantees this. Keep graph and recursion bounds
    // valid for programmatically supplied PackageFiles as well.
    let components = files
        .files
        .keys()
        .filter_map(|file| decl::component_name(file));
    if files
        .manifest
        .ui
        .entries()
        .count()
        .saturating_add(components.clone().count())
        > limits::UI_FILES
    {
        reports.push(Report::new(UiLimit, manifest::MANIFEST_FILE));
        return (None, reports);
    }
    let strings = match PluginStrings::load(&files.files) {
        Ok(strings) => strings,
        Err(error) => {
            reports.push(error);
            return (None, reports);
        }
    };
    let mut call_paths = graph::CallPaths::new(components);
    let mut units = decl::units(&files, &mut reports, &mut call_paths);
    let signatures = units
        .iter()
        .filter(|u| u.kind == WindowKind::Component)
        .map(|u| (u.name, u.props.clone()))
        .collect();
    let mut exprs = Exprs::with_fields(&files.manifest.fields);
    let mut expr_sites = HashMap::new();
    let mut windows = BTreeMap::new();
    let mut components = BTreeMap::new();
    for unit in &mut units {
        let c = Compiler {
            files: &files,
            signatures: &signatures,
            strings: &strings,
            schema,
            exprs: &mut exprs,
            expr_sites: &mut expr_sites,
            source: &mut unit.source,
            props: &unit.props,
            local: &unit.local,
            roots: ROOTS_ALL
                .iter()
                .filter(|&&s| s != stringify!(props) || unit.kind == WindowKind::Component)
                .map(|s| s.to_string())
                .collect(),
            local_uses: LocalUses::default(),
        };
        match c.body(&unit.root) {
            Ok((root, local_uses)) => {
                let template = Template {
                    identity: Identity::default(),
                    kind: unit.kind,
                    root,
                    local: std::mem::take(&mut unit.local),
                    props: std::mem::take(&mut unit.props),
                    local_uses,
                };
                let table = if unit.kind == WindowKind::Component {
                    &mut components
                } else {
                    &mut windows
                };
                table.insert(unit.name.to_owned(), template);
            }
            Err(r) => reports.push(r),
        }
    }
    if !reports.iter().any(|r| r.severity == Severity::Error)
        && let Err(r) = graph::link(&mut windows, &mut components, &exprs)
    {
        reports.push(r);
    }
    if reports.iter().any(|r| r.severity == Severity::Error) {
        let paths = call_paths.resolve();
        for r in &mut reports {
            if r.component_path.len() <= 1
                && let Some(path) = paths.get(&r.file)
            {
                r.component_path = path.clone();
            }
        }
        return (None, reports);
    }
    let package = Package {
        manifest: files.manifest,
        windows,
        components,
        strings,
        exprs,
        fixtures: files.fixtures,
        images: files.images,
        expr_sites,
    };
    (Some(package), reports)
}

struct Compiler<'a, 'b> {
    files: &'a PackageFiles,
    signatures: &'b BTreeMap<&'a str, Signature>,
    strings: &'b PluginStrings,
    schema: &'b SchemaCheck<'b>,
    exprs: &'b mut Exprs,
    expr_sites: &'b mut HashMap<ExprId, SourceSite>,
    source: &'b mut Source<'a>,
    props: &'b Signature,
    local: &'b [LocalDecl],
    roots: Vec<String>,
    local_uses: LocalUses,
}
