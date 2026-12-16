//! Deterministic authoring artefacts. Only static registry tokens are inserted
//! into XML/XPath, never package data or user-provided strings.
use super::*;
use std::fmt::Write;

mod json;
pub use json::{fixture_schema, manifest_schema};

pub fn schema_files() -> [(&'static str, String); 5] {
    let pretty = |v: &Value| serde_json::to_string_pretty(v).unwrap() + "\n";
    [
        ("arcanix-ui-1.xsd", xsd()),      // i18n-ignore: XSD output file
        ("llms.txt", llms_txt()),         // i18n-ignore: agent reference file
        ("reference.md", reference_md()), // i18n-ignore: reference file
        ("manifest.schema.json", pretty(&manifest_schema())), // i18n-ignore: manifest schema file
        ("fixture.schema.json", pretty(&fixture_schema())), // i18n-ignore: fixture schema file
    ]
}

fn elements() -> impl Iterator<Item = &'static ElementSpec> {
    ROOTS.iter().chain(REGISTRY)
}

pub fn xsd() -> String {
    let mut declarations = String::new();
    let mut rules = String::new();
    declarations.push_str("  <xs:attributeGroup name=\"structural\">\n"); // i18n-ignore: XSD group
    for name in DIRECTIVES {
        // i18n-ignore: XML else sentinel
        if *name == "else" {
            declarations
                .push_str("    <xs:attribute name=\"else\" type=\"xs:string\" fixed=\"true\"/>\n"); // i18n-ignore: XSD fixed directive
        } else {
            writeln!(
                declarations,
                "    <xs:attribute name=\"{name}\" type=\"nonempty\"/>" // i18n-ignore: XSD structural attribute
            )
            .unwrap();
        }
    }
    declarations.push_str("  </xs:attributeGroup>\n"); // i18n-ignore: XSD group
    for spec in elements() {
        declare(spec, &mut declarations);
        property_rules(spec, &mut rules);
    }

    // Only the package compiler knows the set of locally declared components.
    let known = elements()
        .map(|s| format!("self::{}", s.name)) // i18n-ignore: XPath element test
        .collect::<Vec<_>>()
        .join(" or "); // i18n-ignore: XPath name tests
    let structural = DIRECTIVES
        .iter()
        .map(|n| format!("name()='{n}'")) // i18n-ignore: XPath directive test
        .collect::<Vec<_>>()
        .join(" or "); // i18n-ignore: XPath directive tests
    // i18n-ignore: Schematron component context
    writeln!(rules, "          <sch:rule context=\"*[not({known})]\">").unwrap();
    // i18n-ignore: Schematron component contract
    writeln!(rules,"            <sch:assert test=\"not(node()[self::* or self::text()[normalize-space()]]) and not(@*[not({structural}) and not(starts-with(name(),'prop-') and string-length(name()) &gt; 5 and normalize-space(.))])\">Components take only props and directives, no content.</sch:assert>").unwrap();
    rules.push_str("          </sch:rule>"); // i18n-ignore: Schematron rule
    include_str!("ui.xsd.in") // i18n-ignore: XSD skeleton
        .replace("\r\n", "\n")
        .replace("          <!-- property rules -->", &rules) // i18n-ignore: Schematron insertion point
        .replace("  <!-- declarations -->", declarations.trim_end()) // i18n-ignore: XSD insertion point
}

fn declare(spec: &ElementSpec, out: &mut String) {
    let name = spec.name;
    if spec.reserved {
        // i18n-ignore: non-instantiable XSD declaration
        writeln!(out, "  <xs:element name=\"{name}\" abstract=\"true\"/>").unwrap();
        return;
    }
    // i18n-ignore: XSD declaration
    writeln!(out, "  <xs:element name=\"{name}\">\n    <xs:complexType>").unwrap();
    let min = spec.min_children;
    let max = spec
        .max_children
        .map_or_else(|| "unbounded".to_owned(), |v| v.to_string()); // i18n-ignore: XSD cardinality
    match spec.children {
        Children::None => (),
        Children::Any => {
            // i18n-ignore: XSD child particle; lax validates every declared name
            writeln!(out,"      <xs:sequence><xs:any namespace=\"##local\" processContents=\"lax\" minOccurs=\"{min}\" maxOccurs=\"{max}\"/></xs:sequence>").unwrap();
        }
        Children::Only(names) => {
            writeln!(
                out,
                "      <xs:choice minOccurs=\"{min}\" maxOccurs=\"{max}\">" // i18n-ignore: XSD restricted choice
            )
            .unwrap();
            for tag in names {
                writeln!(out, "        <xs:element ref=\"{tag}\"/>").unwrap(); // i18n-ignore: child reference
            }
            out.push_str("      </xs:choice>\n"); // i18n-ignore: XSD choice
        }
    }
    if root_element(name).is_none() {
        // i18n-ignore: XSD directive group reference
        out.push_str("      <xs:attributeGroup ref=\"structural\"/>\n");
    }
    for a in spec.attrs {
        let n = a.name;
        write!(out, "      <xs:attribute name=\"{n}\"").unwrap(); // i18n-ignore: XSD property
        if !a.expr && !a.bind {
            if a.required {
                out.push_str(" use=\"required\""); // i18n-ignore: XSD presence
            } else if let Some(v) = a.default {
                write!(out, " default=\"{v}\"").unwrap(); // i18n-ignore: XSD default
            }
        }
        if let AttrType::Enum(options) = a.ty {
            // i18n-ignore: XSD token restriction
            out.push_str("><xs:simpleType><xs:restriction base=\"xs:string\">");
            for token in options {
                write!(out, "<xs:enumeration value=\"{token}\"/>").unwrap(); // i18n-ignore: XSD token
            }
            out.push_str("</xs:restriction></xs:simpleType></xs:attribute>\n"); // i18n-ignore: XSD enum
        } else {
            writeln!(out, " type=\"{}\"/>", xsd_type(a)).unwrap(); // i18n-ignore: XSD type
        }
        if a.expr {
            writeln!(
                out,
                "      <xs:attribute name=\"expr-{n}\" type=\"nonempty\"/>" // i18n-ignore: XSD expression property
            )
            .unwrap();
        }
        if a.bind {
            writeln!(
                out,
                "      <xs:attribute name=\"bind-{n}\" type=\"binding\"/>" // i18n-ignore: XSD local binding
            )
            .unwrap();
        }
    }
    for event in spec.events {
        writeln!(
            out,
            "      <xs:attribute name=\"on-{event}\" type=\"nonempty\"/>" // i18n-ignore: XSD handler
        )
        .unwrap();
    }
    out.push_str("    </xs:complexType>\n  </xs:element>\n"); // i18n-ignore: XSD declaration
}

fn xsd_type(a: &AttrSpec) -> &'static str {
    match (a.ty, a.rule) {
        (_, Rule::Utc) => "utc",               // i18n-ignore: UTC type
        (_, Rule::Percent) => "percent",       // i18n-ignore: percent type
        (_, Rule::Positive) => "positive",     // i18n-ignore: positive number type
        (_, Rule::Segment) => "segment",       // i18n-ignore: path segment type
        (_, Rule::NonEmpty) => "nonempty",     // i18n-ignore: nonempty type
        (AttrType::Text, _) => "xs:string",    // i18n-ignore: XML string type
        (AttrType::Bool, _) => "boolean",      // i18n-ignore: strict bool type
        (AttrType::Number, _) => "finite",     // i18n-ignore: finite number type
        (AttrType::FluentId, _) => "fluentId", // i18n-ignore: Fluent identifier type
        _ => "nonempty",                       // i18n-ignore: nonempty type
    }
}

fn property_rules(spec: &ElementSpec, out: &mut String) {
    let mut checks = Vec::new();
    for a in spec.attrs {
        let name = a.name;
        if a.expr {
            let mut sources = format!("@{name}|@expr-{name}"); // i18n-ignore: XPath sources
            if a.bind {
                write!(sources, "|@bind-{name}").unwrap(); // i18n-ignore: XPath binding source
            }
            if a.rule == Rule::TextSlot {
                write!(sources, "|@{name}-id").unwrap(); // i18n-ignore: XPath translated source
            }
            let cmp = if a.required { "=" } else { "&lt;=" }; // i18n-ignore: XPath cardinality
            checks.push(format!("count({sources}) {cmp} 1")); // i18n-ignore: XPath source count
        }
        if a.rule == Rule::Args {
            let slot = name.strip_suffix("-args").unwrap(); // i18n-ignore: Fluent argument suffix
            checks.push(format!("not(@{name}) or @{slot}-id")); // i18n-ignore: XPath translation check
        }
    }
    if spec.group == PropertyGroup::Time {
        checks.push("count(@at|@expr-at|@timer) = 1".into()); // i18n-ignore: XPath time alternatives
    }
    if spec.group == PropertyGroup::Slider {
        // A missing literal uses the registry default unless the corresponding
        // expression is present. Static bounds still constrain a literal value
        // when only the other bound is dynamic.
        let bound = |name| {
            let value = spec.attr(name).unwrap().default.unwrap();
            let len = value.len();
            format!(
                "number(translate(concat(@{name}, substring('{value}', 1 + {len} * boolean(@{name}))), '+', ''))" // i18n-ignore: XPath literal or default
            )
        };
        let min = bound(stringify!(min));
        let max = bound(stringify!(max));
        let value = "number(translate(@value, '+', ''))"; // i18n-ignore: XPath slider value
        checks.push(format!("@expr-min or @expr-max or {min} &lt; {max}")); // i18n-ignore: XPath static bounds
        checks.push(format!("@expr-min or not(@value) or {min} &lt;= {value}")); // i18n-ignore: XPath lower bound
        checks.push(format!("@expr-max or not(@value) or {value} &lt;= {max}")); // i18n-ignore: XPath upper bound
    }
    if checks.is_empty() {
        return;
    }
    writeln!(out, "          <sch:rule context=\"{}\">", spec.name).unwrap(); // i18n-ignore: Schematron target
    for check in checks {
        writeln!(
            out,
            "            <sch:assert test=\"{check}\">Invalid {} properties.</sch:assert>", // i18n-ignore: Schematron assertion
            spec.name
        )
        .unwrap();
    }
    out.push_str("          </sch:rule>\n"); // i18n-ignore: Schematron rule
}

pub fn llms_txt() -> String {
    reference(true)
}
pub fn reference_md() -> String {
    reference(false)
}

fn reference(compact: bool) -> String {
    let mut out = format!("# Arcanix plugin UI {}.{}\n\n", SUPPORTED.0, SUPPORTED.1); // i18n-ignore: SDK document title
    out.push_str(&include_str!("authoring.md").replace("\r\n", "\n")); // i18n-ignore: SDK guide source
    out.push_str("\nTheme icons: "); // i18n-ignore: SDK icon list
    for (i, icon) in THEME_ICONS.iter().enumerate() {
        if i != 0 {
            out.push_str(", ");
        }
        write!(out, "`{}`", icon.name()).unwrap();
    }
    out.push_str(".\n\n## Registry\n"); // i18n-ignore: SDK catalogue heading
    for spec in elements() {
        let heading = if compact { "-" } else { "\n###" };
        write!(out, "{} `{}`", heading, spec.name).unwrap();
        if spec.reserved {
            out.push_str(": reserved, unavailable in this preview.\n"); // i18n-ignore: SDK reservation notice
            continue;
        }
        if spec.name != spec.canonical {
            write!(out, " = `{}`", spec.canonical).unwrap();
        }
        let count = spec
            .max_children
            .map_or_else(|| "*".to_string(), |n| n.to_string());
        write!(out, ": {}..{count} children", spec.min_children).unwrap(); // i18n-ignore: SDK cardinality
        for event in spec.events {
            write!(out, ", `on-{event}`").unwrap(); // i18n-ignore: SDK event
        }
        if !compact {
            out.push('\n');
        }
        for a in spec.attrs {
            out.push_str(if compact { "; " } else { "- " });
            write!(out, "`{}` ", a.name).unwrap();
            if let Enum(choices) = a.ty {
                out.push_str(&choices.join("/"));
            } else if a.rule != Rule::Plain {
                write!(out, "{:?}", a.rule).unwrap();
            } else {
                write!(out, "{:?}", a.ty).unwrap();
            }
            if a.required {
                out.push_str(" required"); // i18n-ignore: SDK required property
            }
            if let Some(value) = a.default {
                write!(out, "={}", value).unwrap();
            }
            if a.expr {
                out.push_str(" expr"); // i18n-ignore: SDK expression metadata
            }
            if a.bind {
                out.push_str(" bind"); // i18n-ignore: SDK binding metadata
            }
            if !compact {
                out.push('\n');
            }
        }
        if compact {
            out.push('\n');
        }
    }
    out
}
