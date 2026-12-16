//! Declarative plugin UI. Reading and validating a package never starts a plugin.
pub mod check;
pub mod compile;
pub mod expr;
mod fixtures;
pub mod handler;
mod images;
pub mod limits;
mod manifest;
mod package;
pub mod registry;
pub mod render;
mod settings;
pub mod state;
mod strings;
#[cfg(test)]
mod tests;
pub mod view;
pub mod xml;

pub use check::check;
pub use compile::*;
pub use expr::*;
pub use fixtures::*;
pub use handler::*;
pub use images::*;
pub use manifest::*;
pub use package::*;
pub use registry::*;
pub use render::*;
pub use settings::Settings;
pub use state::{Activation, Effect, Epoch, Gesture, RunContext, WindowState};
pub use strings::PluginStrings;
pub use xml::*;

use crate::theme::{DiagKind, Diagnostic};
use std::ops::Range;

/// A capability belongs to a particular allocation. Equality by pointer is
/// safe here: the token itself keeps that allocation alive. No counters to
/// wrap, global state, hashes or addresses converted to integers.
#[derive(Clone, Debug, Default)]
struct Identity(std::sync::Arc<()>);

impl PartialEq for Identity {
    fn eq(&self, other: &Self) -> bool {
        std::sync::Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Identity {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
    Observation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    pub line: usize,
    pub col: usize,
    pub end_line: usize,
    pub end_col: usize,
}

#[derive(Clone, Debug)]
pub struct Report {
    pub diag: Diagnostic,
    pub severity: Severity,
    pub file: String,
    /// Byte offsets into the original UTF-8 source, exclusive end.
    pub range: Option<Range<usize>>,
    pub component_path: Vec<String>,
    pub suggestion: Option<String>,
    /// One-based Unicode character positions; never reopen a file to print these.
    pub location: Location,
}

impl Report {
    pub fn new(kind: DiagKind, file: impl Into<String>) -> Self {
        Self {
            diag: Diagnostic::new(kind),
            severity: Severity::Error,
            file: file.into(),
            range: None,
            component_path: Vec::new(),
            suggestion: None,
            location: Location {
                line: 1,
                col: 1,
                end_line: 1,
                end_col: 1,
            },
        }
    }

    pub fn at(kind: DiagKind, file: impl Into<String>, source: &str, span: Range<usize>) -> Self {
        let start = source.floor_char_boundary(span.start);
        let end = source.ceil_char_boundary(span.end.max(start));
        let position = |offset: usize| {
            let prefix = &source[..offset];
            let line = 1 + prefix.bytes().filter(|&b| b == b'\n').count();
            let col = 1 + prefix
                .rsplit_once('\n')
                .map_or(prefix, |(_, tail)| tail)
                .chars()
                .count();
            (line, col)
        };
        let (line, col) = position(start);
        let (end_line, end_col) = position(end);
        Self {
            range: Some(start..end),
            location: Location {
                line,
                col,
                end_line,
                end_col,
            },
            ..Self::new(kind, file)
        }
    }
}
