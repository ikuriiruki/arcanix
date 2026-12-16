//! XML syntax only. Never feed an expression result back into this reader.
use super::{Report, limits::*};
use crate::theme::DiagKind::{self, UiLimit, UiXml, UiXmlDtd};
use roxmltree::{Document, Error, Node, ParsingOptions};
use std::ops::Range;

#[derive(Debug, Clone)]
pub struct XNode {
    pub name: String,
    pub attrs: Vec<XAttr>,
    pub children: Vec<XNode>,
    pub range: Range<usize>,
}

impl XNode {
    pub fn attr(&self, name: &str) -> Option<&XAttr> {
        self.attrs.iter().find(|a| a.name == name)
    }
}

#[derive(Debug, Clone)]
pub struct XAttr {
    pub name: String,
    pub value: String,
    /// Original UTF-8 bytes between quotes, *before* XML normalisation. If
    /// these differ from `value`, report this whole range, not a decoded offset.
    pub range: Range<usize>,
}

type Issue = (DiagKind, Range<usize>);

pub fn parse_xml(file: &str, src: &str) -> Result<XNode, Vec<Report>> {
    if src.len() as u64 > UI_FILE {
        return Err(vec![Report::new(UiLimit, file)]);
    }
    read(src).map_err(|(kind, range)| vec![Report::at(kind, file, src, range)])
}

fn read(src: &str) -> Result<XNode, Issue> {
    let offset = check_declaration(src)?;
    let document = &src[offset..];
    let shift = |(kind, range)| (kind, absolute(range, offset));
    guard_source(document).map_err(shift)?;
    let opts = ParsingOptions {
        allow_dtd: false,
        // roxmltree includes its own synthetic document node.
        nodes_limit: XML_NODES as u32 + 1,
        ..Default::default()
    };
    let doc = Document::parse_with_options(document, opts).map_err(|err| {
        let kind = match err {
            Error::DtdDetected => UiXmlDtd,
            Error::NodesLimitReached
            | Error::AttributesLimitReached
            | Error::NamespacesLimitReached => UiLimit,
            _ => UiXml,
        };
        // Do not retain the parser error text (it can quote arbitrary input).
        let pos = err.pos();
        let row: usize = document
            .split_inclusive('\n')
            .take(pos.row.saturating_sub(1) as usize)
            .map(str::len)
            .sum();
        let start = document[row..]
            .char_indices()
            .nth(pos.col.saturating_sub(1) as usize)
            .map_or(document.len(), |(col, _)| row + col);
        shift((kind, start..document.ceil_char_boundary(start + 1)))
    })?;
    convert(doc.root_element(), 1, offset).map_err(shift)
}

fn absolute(range: Range<usize>, offset: usize) -> Range<usize> {
    range.start + offset..range.end + offset
}

fn xml_space(b: u8) -> bool {
    matches!(b, b' ' | b'\n' | b'\t' | b'\r')
}

fn skip_space(bytes: &[u8], at: &mut usize) -> bool {
    let count = bytes[*at..].iter().take_while(|&&b| xml_space(b)).count();
    *at += count;
    count != 0
}

fn bad_declaration(src: &str, at: usize) -> Issue {
    (UiXml, at..src.ceil_char_boundary(at + 1))
}

fn declaration_value(src: &str, at: &mut usize, name: &[u8]) -> Result<Range<usize>, Issue> {
    let bytes = src.as_bytes();
    if !bytes[*at..].starts_with(name) {
        return Err(bad_declaration(src, *at));
    }
    *at += name.len();
    skip_space(bytes, at);
    if bytes.get(*at) != Some(&b'=') {
        return Err(bad_declaration(src, *at));
    }
    *at += 1;
    skip_space(bytes, at);
    let Some(quote @ (b'\'' | b'"')) = bytes.get(*at).copied() else {
        return Err(bad_declaration(src, *at));
    };
    let start = *at + 1;
    let size = bytes[start..]
        .iter()
        .position(|&b| b == quote)
        .ok_or_else(|| bad_declaration(src, *at))?;
    let range = start..start + size;
    if size > ATTRIBUTE_BYTES {
        return Err((UiLimit, range));
    }
    *at = range.end + 1;
    Ok(range)
}

// roxmltree discards declarations without checking pseudo-attribute values.
// Validate XMLDecl here and parse its suffix once, lifting all ranges back
// to the original input. The source is already UTF-8; encoding is only syntax.
fn check_declaration(src: &str) -> Result<usize, Issue> {
    let bytes = src.as_bytes();
    let bom = if src.starts_with('\u{feff}') { 3 } else { 0 };
    if !bytes[bom..].starts_with(b"<?xml") {
        return Ok(0);
    }
    let mut at = bom + 5;
    if !skip_space(bytes, &mut at) {
        return Err(bad_declaration(src, at));
    }
    let version = declaration_value(src, &mut at, b"version")?;
    let value = &bytes[version.clone()];
    if !matches!(value, [b'1', b'.', digits @ ..] if !digits.is_empty() && digits.iter().all(u8::is_ascii_digit))
    {
        return Err((UiXml, version));
    }
    let mut spaced = skip_space(bytes, &mut at);
    if spaced && bytes[at..].starts_with(b"encoding") {
        let encoding = declaration_value(src, &mut at, b"encoding")?;
        if !matches!(&bytes[encoding.clone()], [first, tail @ ..]
            if first.is_ascii_alphabetic() && tail.iter().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')))
        {
            return Err((UiXml, encoding));
        }
        spaced = skip_space(bytes, &mut at);
    }
    if spaced && bytes[at..].starts_with(b"standalone") {
        let standalone = declaration_value(src, &mut at, b"standalone")?;
        if !matches!(&bytes[standalone.clone()], b"yes" | b"no") {
            return Err((UiXml, standalone));
        }
        skip_space(bytes, &mut at);
    }
    if !bytes[at..].starts_with(b"?>") {
        return Err(bad_declaration(src, at));
    }
    let body = at + 2;
    // A BOM has meaning only at the beginning of the original file.
    if src[body..].starts_with('\u{feff}') {
        return Err((UiXml, body..body + 3));
    }
    Ok(body)
}

// A bounded lexical guard, not a second XML parser. Count assignments before
// roxmltree's pairwise duplicate check, and reject namespaces before they can
// propagate to descendants (even xmlns="" and the implicit xml prefix).
// Keep comments opaque: their text is neither markup nor entity references.
fn guard_source(src: &str) -> Result<(), Issue> {
    let bytes = src.as_bytes();
    let mut tag = false;
    let mut attrs = 0;
    let mut i = 0;
    while i < bytes.len() {
        let rest = &bytes[i..];
        match rest[0] {
            b'<' if rest.starts_with(b"<!--") || rest.starts_with(b"<![CDATA[") => {
                let (skip, end) = if rest.starts_with(b"<!--") {
                    (4, "-->")
                } else {
                    (9, "]]>")
                };
                let start = i + skip;
                let len = src[start..].find(end).ok_or((UiXml, i..start))?;
                i = start + len + end.len();
                continue;
            }
            b'<' if rest.starts_with(b"<!DOCTYPE") => return Err((UiXmlDtd, i..i + 9)),
            b'<' if rest.starts_with(b"<?") => return Err((UiXml, i..i + 2)),
            b'<' => {
                tag = true;
                attrs = 0;
            }
            b'>' => tag = false,
            b':' if tag => return Err((UiXml, i..i + 1)),
            b'x' if tag
                && rest.starts_with(b"xmlns")
                && bytes[i - 1].is_ascii_whitespace()
                && rest
                    .get(5)
                    .is_some_and(|b| b.is_ascii_whitespace() || *b == b'=') =>
            {
                return Err((UiXml, i..i + 5));
            }
            b'=' if tag => {
                attrs += 1;
                if attrs > ATTRIBUTES {
                    return Err((UiLimit, i..i + 1));
                }
            }
            quote @ (b'\'' | b'"') if tag => {
                let start = i + 1;
                let length = bytes[start..]
                    .iter()
                    .position(|&b| b == quote)
                    .ok_or((UiXml, i..start))?;
                let end = start + length;
                if length > ATTRIBUTE_BYTES {
                    return Err((UiLimit, start..end));
                }
                if let Some(offset) = src[start..end].find("&#") {
                    let at = start + offset;
                    return Err((UiXml, at..at + 2));
                }
                i = end;
            }
            b'&' if rest.starts_with(b"&#") => return Err((UiXml, i..i + 2)),
            _ => {}
        }
        i += 1;
    }
    Ok(())
}

fn convert(node: Node<'_, '_>, depth: usize, offset: usize) -> Result<XNode, Issue> {
    if depth > XML_DEPTH || node.attributes().len() > ATTRIBUTES {
        return Err((UiLimit, node.range()));
    }
    if node.tag_name().namespace().is_some() || node.namespaces().next().is_some() {
        return Err((UiXml, node.range()));
    }
    let mut attrs = Vec::with_capacity(node.attributes().len());
    for attr in node.attributes() {
        if attr.namespace().is_some() {
            return Err((UiXml, attr.range_qname()));
        }
        if attr.name().len() > ATTRIBUTE_BYTES || attr.value().len() > ATTRIBUTE_BYTES {
            return Err((UiLimit, attr.range()));
        }
        attrs.push(XAttr {
            name: attr.name().to_owned(),
            value: attr.value().to_owned(),
            range: absolute(attr.range_value(), offset),
        });
    }
    let mut children = Vec::new();
    for child in node.children() {
        if child.is_element() {
            children.push(convert(child, depth + 1, offset)?);
        } else if !child.is_comment() && !child.text().is_some_and(|s| s.bytes().all(xml_space)) {
            return Err((UiXml, child.range()));
        }
    }
    Ok(XNode {
        name: node.tag_name().name().to_owned(),
        attrs,
        children,
        range: absolute(node.range(), offset),
    })
}
