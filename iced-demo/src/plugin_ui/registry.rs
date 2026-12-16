//! Format 1.0 vocabulary. Properties are distinct from structural directives,
//! event handlers, bindings and component arguments. A binding supplies a value,
//! never a second property or permission to dispatch an effect.
mod schema;
pub use schema::*;

use super::{ImageTable, SUPPORTED, limits, manifest::segment, parse_utc};
use crate::theme::Icon;
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Children {
    None,
    Any,
    Only(&'static [&'static str]),
}

/// Constraints involving more than one property. Kept in the registry so
/// aliases inherit the complete contract, not just the individual attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PropertyGroup {
    Independent,
    Time,
    Choices,
    Slider,
    Input,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ElementSpec {
    pub name: &'static str,
    pub canonical: &'static str,
    pub attrs: &'static [AttrSpec],
    pub group: PropertyGroup,
    pub children: Children,
    pub min_children: usize,
    pub max_children: Option<usize>,
    /// Unprefixed names. Only click is a gesture.
    pub events: &'static [&'static str],
    pub since: (u16, u16),
    pub reserved: bool,
}

impl ElementSpec {
    pub fn attr(&self, name: &str) -> Option<&'static AttrSpec> {
        self.attrs.iter().find(|a| a.name == name)
    }

    /// Validate a resolved control value with its sibling properties. This
    /// pure predicate can also check an edit against the same effective props.
    /// No bindings are resolved and no handlers are invoked here.
    pub fn accepts_control_value<'a>(
        &self,
        value: &Value,
        get: impl Fn(&str) -> Option<&'a Value>,
    ) -> bool {
        if !self
            .attr(stringify!(value))
            .is_some_and(|a| a.bind && a.accepts_value(value))
        {
            return false;
        }
        let default = |name| self.attr(name).and_then(|a| a.default);
        match self.group {
            PropertyGroup::Choices => {
                let (Some(values), Some(labels)) =
                    (get(stringify!(values)), get(stringify!(labels)))
                else {
                    return false;
                };
                self.attr(stringify!(values))
                    .is_some_and(|a| a.accepts_value(values))
                    && self
                        .attr(stringify!(labels))
                        .is_some_and(|a| a.accepts_value(labels))
                    && values.as_array().zip(labels.as_array()).is_some_and(
                        |(options, captions)| {
                            options.len() == captions.len() && options.contains(value)
                        },
                    )
            }
            PropertyGroup::Slider => {
                let number = |name| match get(name) {
                    Some(v) => v.as_f64(),
                    None => default(name).and_then(|s| s.parse::<f64>().ok()),
                };
                let (Some(min), Some(max), Some(step), Some(value)) = (
                    number(stringify!(min)),
                    number(stringify!(max)),
                    number(stringify!(step)),
                    value.as_f64(),
                ) else {
                    return false;
                };
                min < max
                    && (max - min).is_finite()
                    && step.is_finite()
                    && step > 0.0
                    && (min..=max).contains(&value)
            }
            PropertyGroup::Input => {
                let kind = match get(stringify!(type)) {
                    Some(v) => v.as_str(),
                    None => default(stringify!(type)),
                };
                match kind {
                    Some("text") => value.is_string(), // i18n-ignore: text input type
                    Some("number") => value.is_number(), // i18n-ignore: numeric input type
                    _ => false,
                }
            }
            PropertyGroup::Independent => true, // boolean controls
            PropertyGroup::Time => false,
        }
    }

    pub fn accepts_count(&self, n: usize) -> bool {
        self.min_children <= n && self.max_children.is_none_or(|max| n <= max)
    }

    pub fn accepts_child(&self, name: &str) -> bool {
        if root_element(name).is_some() || element(name).is_some_and(|s| s.reserved) {
            return false;
        }
        match self.children {
            Children::None => false,
            Children::Any => true, // Resolve package-specific component names separately.
            Children::Only(names) => names.contains(&name),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttrType {
    Text,
    Bool,
    Number,
    Enum(&'static [&'static str]),
    Icon,
    Image,
    FluentId,
    Json,
    Path,
}

/// Refinements shared by literal and evaluated values. Cross-property checks
/// (e.g. comparing a slider value to its actual range) also need the other slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    Plain,
    TextSlot,
    Args,
    Utc,
    Percent,
    Positive,
    Choices,
    Labels,
    NonEmpty,
    Segment,
    Input,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttrSpec {
    pub name: &'static str,
    pub ty: AttrType,
    /// For text slots and bindable inputs this applies to the whole group of
    /// alternatives, not only the literal attribute.
    pub required: bool,
    pub default: Option<&'static str>,
    pub expr: bool,
    pub bind: bool,
    pub rule: Rule,
}

impl AttrSpec {
    const fn new(name: &'static str, ty: AttrType) -> Self {
        Self {
            name,
            ty,
            required: false,
            default: None,
            expr: false,
            bind: false,
            rule: Rule::Plain,
        }
    }
    const fn required(self) -> Self {
        Self {
            required: true,
            ..self
        }
    }
    const fn expr(self) -> Self {
        Self { expr: true, ..self }
    }
    const fn bound(self) -> Self {
        Self {
            bind: true,
            expr: true,
            required: true,
            ..self
        }
    }
    const fn default(self, value: &'static str) -> Self {
        Self {
            default: Some(value),
            ..self
        }
    }
    const fn rule(self, rule: Rule) -> Self {
        Self { rule, ..self }
    }

    pub fn accepts_literal(&self, s: &str) -> bool {
        if s.len() > limits::ATTRIBUTE_BYTES {
            return false;
        }
        match self.ty {
            AttrType::Number => s.parse::<f64>().is_ok_and(|n| self.accepts_number(n)),
            AttrType::Bool => s.parse::<bool>().is_ok(),
            AttrType::Json => serde_json::from_str(s).is_ok_and(|v| self.accepts_value(&v)),
            _ => self.accepts_string(s, true),
        }
    }

    /// Check the type of an evaluated value. Asset membership is checked with
    /// accepts_asset; a string that looks like a path is never a dynamic id.
    pub fn accepts_value(&self, v: &Value) -> bool {
        match (self.ty, v) {
            (AttrType::Number, Value::Number(n)) => {
                n.as_f64().is_some_and(|n| self.accepts_number(n))
            }
            (AttrType::Bool, Value::Bool(_)) => true,
            (AttrType::Text, Value::Number(n)) if self.rule == Rule::Input => {
                n.as_f64().is_some_and(f64::is_finite)
            }
            (AttrType::Json, v) => match self.rule {
                Rule::Choices | Rule::Labels => v.as_array().is_some_and(|items| {
                    let mut unique = BTreeSet::new();
                    !items.is_empty()
                        && items.len() <= limits::DATA_ARRAY
                        && items.iter().all(|v| {
                            v.as_str().is_some_and(|s| {
                                if self.rule == Rule::Labels {
                                    fluent_id(s)
                                } else {
                                    !s.trim().is_empty() && unique.insert(s)
                                }
                            })
                        })
                }),
                Rule::Args => v.as_object().is_some_and(|args| {
                    args.values().all(|v| {
                        v.as_str()
                            .is_some_and(|s| !s.trim().is_empty() && s.len() <= limits::EXPR_BYTES)
                    })
                }),
                _ => v.is_object(),
            },
            (_, Value::String(s)) => self.accepts_string(s, false),
            _ => false,
        }
    }

    fn accepts_number(&self, n: f64) -> bool {
        n.is_finite()
            && match self.rule {
                Rule::Percent => (0.0..=100.0).contains(&n),
                Rule::Positive => n > 0.0,
                _ => true,
            }
    }

    fn accepts_string(&self, s: &str, literal: bool) -> bool {
        match self.ty {
            AttrType::Text => match self.rule {
                Rule::Utc => parse_utc(s).is_some(),
                Rule::NonEmpty => !s.trim().is_empty(),
                Rule::Segment => segment(s),
                _ => true,
            },
            AttrType::Enum(options) => options.contains(&s),
            AttrType::FluentId => fluent_id(s),
            AttrType::Icon | AttrType::Image => segment(s) || literal && crate::theme::relative(s),
            AttrType::Path => literal && crate::theme::relative(s),
            _ => false,
        }
    }

    pub fn accepts_asset(&self, images: &ImageTable, name: &str, literal: bool) -> bool {
        match self.ty {
            AttrType::Icon if theme_icon(name).is_some() => true,
            AttrType::Icon | AttrType::Image => {
                images.by_id(name).is_some() || literal && images.by_path(name).is_some()
            }
            AttrType::Path => literal && images.by_path(name).is_some(),
            _ => false,
        }
    }
}

fn fluent_id(s: &str) -> bool {
    s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

/// New shell icons require an explicit decision before plugins can use them.
pub const THEME_ICONS: &[Icon] = &[
    Icon::Timer,
    Icon::Cloud,
    Icon::Music,
    Icon::Folder,
    Icon::Settings,
    Icon::Power,
    Icon::Search,
    Icon::Calendar,
    Icon::Check,
    Icon::Minimize,
    Icon::Close,
    Icon::Refresh,
    Icon::ChevronRight,
    Icon::Palette,
    Icon::Controls,
    Icon::Menu,
    Icon::Window,
    Icon::Play,
    Icon::Activity,
];

pub fn theme_icon(name: &str) -> Option<Icon> {
    THEME_ICONS.iter().copied().find(|icon| icon.name() == name)
}

pub fn element(name: &str) -> Option<&'static ElementSpec> {
    REGISTRY.iter().find(|s| s.name == name)
}

pub fn root_element(name: &str) -> Option<&'static ElementSpec> {
    ROOTS.iter().find(|s| s.name == name)
}

// i18n-ignore: XML structural attribute names
pub const DIRECTIVES: &[&str] = &["if", "else-if", "else", "for", "key"];

use AttrType::{Bool, Enum, FluentId, Image, Json, Number, Text};
// Keep XML spellings (including hyphenated slots) at their declaration site.
macro_rules! attr {
    ($name:ident $(- $tail:ident)?, $ty:expr) => {
        AttrSpec::new(concat!(stringify!($name) $(, "-", stringify!($tail))?), $ty)
    }
}
macro_rules! tokens {
    ($($token:ident)|+) => { Enum(&[$(stringify!($token)),+]) }
}

const SIZE: AttrType = tokens!(s | m | l);
const PADDING: AttrSpec = attr!(padding, SIZE);
const FILL: AttrSpec = attr!(fill, tokens!(none | width | height | both));
const LAYOUT: &[AttrSpec] = &[
    attr!(gap, SIZE),
    PADDING,
    attr!(align, tokens!(start | center | end)),
    FILL,
];
const ROLE: AttrSpec = attr!(role, tokens!(title | body | caption | strong)).default("body"); // i18n-ignore: type role
const TONE: AttrSpec = attr!(tone, tokens!(primary | secondary)).default("primary"); // i18n-ignore: text tone
const TEXT: AttrSpec = attr!(text, Text).expr().rule(Rule::TextSlot);
const TEXT_ID: AttrSpec = attr!(text - id, FluentId);
const TEXT_ARGS: AttrSpec = attr!(text - args, Json).rule(Rule::Args);
const AMOUNT: AttrSpec = attr!(amount, Number).expr().required().rule(Rule::Percent);
const LEVEL: AttrSpec = attr!(level, tokens!(ok | warn | critical | neutral | accent)).expr();
const ENABLED: AttrSpec = attr!(enabled, Bool).expr().default("true"); // i18n-ignore: enabled flag
const CLICK: &[&str] = &["click"]; // i18n-ignore: activation event
const CHANGE: &[&str] = &["change"]; // i18n-ignore: input event
const CHECK: &[AttrSpec] = &[
    attr!(value, Bool).bound(),
    TEXT,
    TEXT_ID,
    TEXT_ARGS,
    ENABLED,
];
const CHOICES: &[AttrSpec] = &[
    attr!(value, Text).bound().rule(Rule::NonEmpty),
    attr!(values, Json).required().rule(Rule::Choices),
    attr!(labels, Json).required().rule(Rule::Labels),
    ENABLED,
];

const fn leaf(name: &'static str, attrs: &'static [AttrSpec]) -> ElementSpec {
    ElementSpec {
        name,
        canonical: name,
        attrs,
        group: PropertyGroup::Independent,
        children: Children::None,
        min_children: 0,
        max_children: Some(0),
        events: &[],
        since: SUPPORTED,
        reserved: false,
    }
}

const fn container(name: &'static str, attrs: &'static [AttrSpec], single: bool) -> ElementSpec {
    ElementSpec {
        children: Children::Any,
        min_children: single as usize,
        max_children: if single { Some(1) } else { None },
        ..leaf(name, attrs)
    }
}

const fn reserved(name: &'static str) -> ElementSpec {
    ElementSpec {
        reserved: true,
        ..leaf(name, &[])
    }
}

pub static ROOTS: &[ElementSpec] = &[
    container(
        stringify!(window),
        &[
            attr!(format, Enum(&["1"])).required(),
            attr!(kind, tokens!(popup | window | settings)).required(),
            attr!(local, Json),
            attr!(local - types, Json),
        ],
        true,
    ),
    container(
        stringify!(component),
        &[
            attr!(format, Enum(&["1"])).required(),
            attr!(name, Text).required().rule(Rule::Segment),
            attr!(props, Text),
        ],
        true,
    ),
];

const COLUMN: ElementSpec = container(stringify!(column), LAYOUT, false);
const BUTTON: ElementSpec = ElementSpec {
    events: CLICK,
    ..leaf(
        stringify!(button),
        &[
            TEXT.required(),
            TEXT_ID,
            TEXT_ARGS,
            attr!(icon, AttrType::Icon).expr(),
            attr!(variant, tokens!(glow | primary | secondary | quiet)).default("secondary"), // i18n-ignore: button token
            ENABLED,
        ],
    )
};

pub static REGISTRY: &[ElementSpec] = &[
    COLUMN,
    ElementSpec {
        name: stringify!(stack),
        ..COLUMN
    },
    container(stringify!(row), LAYOUT, false),
    container(stringify!(card), LAYOUT, false),
    container(stringify!(list), LAYOUT, false),
    container(stringify!(scroll), &[PADDING, FILL], true),
    leaf(stringify!(spacer), &[FILL]),
    leaf(stringify!(divider), &[]),
    leaf(
        stringify!(text),
        &[TEXT.required(), TEXT_ID, TEXT_ARGS, ROLE, TONE],
    ),
    leaf(
        stringify!(icon),
        &[attr!(name, AttrType::Icon).expr().required()],
    ),
    leaf(stringify!(image), &[attr!(src, Image).expr().required()]),
    leaf(
        stringify!(value),
        &[
            attr!(number, Number).expr().required(),
            attr!(format, tokens!(number | percent)).default("number"), // i18n-ignore: number format
            ROLE,
            TONE,
        ],
    ),
    leaf(
        stringify!(meter),
        &[
            attr!(label, Text).expr().rule(Rule::TextSlot),
            attr!(label - id, FluentId),
            attr!(label - args, Json).rule(Rule::Args),
            attr!(caption, Text).expr().rule(Rule::TextSlot),
            attr!(caption - id, FluentId),
            attr!(caption - args, Json).rule(Rule::Args),
            AMOUNT,
            LEVEL.default("accent"), // i18n-ignore: meter level
        ],
    ),
    leaf(stringify!(progress), &[AMOUNT, LEVEL.default("accent")]), // i18n-ignore: bar level
    ElementSpec {
        group: PropertyGroup::Time,
        ..leaf(
            stringify!(time),
            &[
                attr!(at, Text).expr().rule(Rule::Utc),
                attr!(timer, Text).rule(Rule::NonEmpty),
                attr!(mode, tokens!(until | ago | duration | countdown)).default("until"), // i18n-ignore: time mode
                TEXT_ID,
                TEXT_ARGS,
                ROLE,
                TONE,
            ],
        )
    },
    leaf(
        stringify!(badge),
        &[
            TEXT.required(),
            TEXT_ID,
            TEXT_ARGS,
            LEVEL.default("neutral"), // i18n-ignore: badge level
        ],
    ),
    leaf(stringify!(skeleton), &[]),
    ElementSpec {
        events: CLICK,
        ..leaf(
            stringify!(detail),
            &[
                attr!(tile, Image).expr().required(),
                attr!(title, Text).expr().required().rule(Rule::TextSlot),
                attr!(title - id, FluentId),
                attr!(title - args, Json).rule(Rule::Args),
                attr!(secondary, Text).expr().rule(Rule::TextSlot),
                attr!(secondary - id, FluentId),
                attr!(secondary - args, Json).rule(Rule::Args),
                attr!(reset, Text).expr().required().rule(Rule::Utc),
                AMOUNT,
                LEVEL.required(),
                attr!(selected, Bool).expr().default("false"), // i18n-ignore: selection flag
                ENABLED,
            ],
        )
    },
    BUTTON,
    ElementSpec {
        name: stringify!(action),
        ..BUTTON
    },
    ElementSpec {
        events: CHANGE,
        ..leaf(stringify!(toggle), CHECK)
    },
    ElementSpec {
        events: CHANGE,
        ..leaf(stringify!(checkbox), CHECK)
    },
    ElementSpec {
        events: CHANGE,
        group: PropertyGroup::Choices,
        ..leaf(stringify!(segments), CHOICES)
    },
    ElementSpec {
        events: CHANGE,
        group: PropertyGroup::Choices,
        ..leaf(stringify!(select), CHOICES)
    },
    ElementSpec {
        events: CHANGE,
        group: PropertyGroup::Slider,
        ..leaf(
            stringify!(slider),
            &[
                attr!(value, Number).bound(),
                attr!(min, Number).expr().default("0"),
                attr!(max, Number).expr().default("100"),
                attr!(step, Number).expr().default("1").rule(Rule::Positive),
                ENABLED,
            ],
        )
    },
    ElementSpec {
        events: &["input"], // i18n-ignore: editing event
        group: PropertyGroup::Input,
        ..leaf(
            stringify!(input),
            &[
                attr!(type, tokens!(text | number)).default("text"), // i18n-ignore: input kind
                attr!(value, Text).bound().rule(Rule::Input),
                ENABLED,
            ],
        )
    },
    reserved(stringify!(grid)),
    reserved(stringify!(tabs)),
    reserved(stringify!(secret)),
    reserved(stringify!(header)),
    reserved(stringify!(slot)),
];
