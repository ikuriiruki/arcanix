use super::*;
use std::ops::Range;

/// No source bytes are retained. The renderer prepends the active call sites
/// to the structural path, and the actual call chain to component_path.
#[derive(Clone, Debug)]
pub struct SourceSite {
    pub file: Arc<str>,
    pub range: Range<usize>,
    pub location: Location,
    pub component_path: Arc<[String]>,
    pub path: Arc<[u32]>,
}

impl SourceSite {
    pub fn report(&self, kind: DiagKind) -> Report {
        Report {
            range: Some(self.range.clone()),
            location: self.location,
            component_path: self.component_path.to_vec(),
            ..Report::new(kind, self.file.as_ref())
        }
    }
}

/// Avoid rescanning an entire XML prefix for every node and attribute.
pub(super) struct Source<'a> {
    text: &'a str,
    file: Arc<str>,
    name: Arc<[String]>,
    lines: Vec<usize>,
    continuation: Vec<usize>,
    pub path: Vec<u32>,
}

impl<'a> Source<'a> {
    pub fn new(file: &str, name: &str, text: &'a str) -> Self {
        let mut lines = vec![0];
        let mut continuation = vec![];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                lines.push(i + 1);
            }
            if b & 0xc0 == 0x80 {
                continuation.push(i);
            }
        }
        Self {
            text,
            file: file.into(),
            name: Arc::from([name.to_owned()]),
            lines,
            continuation,
            path: vec![],
        }
    }

    fn pos(&self, at: usize) -> (usize, usize) {
        let line = self.lines.partition_point(|&i| i <= at);
        let start = self.lines[line - 1];
        let count = |x: usize| self.continuation.partition_point(|&i| i < x);
        (line, 1 + (at - start) - (count(at) - count(start)))
    }

    pub fn site(&self, range: Range<usize>) -> SourceSite {
        let (line, col) = self.pos(range.start);
        let (end_line, end_col) = self.pos(range.end);
        SourceSite {
            file: self.file.clone(),
            range,
            location: Location {
                line,
                col,
                end_line,
                end_col,
            },
            component_path: self.name.clone(),
            path: self.path.as_slice().into(),
        }
    }

    pub fn part(&self, a: &XAttr, range: Range<usize>) -> SourceSite {
        if self.text.get(a.range.clone()) != Some(a.value.as_str())
            || a.value.get(range.clone()).is_none()
        {
            return self.site(a.range.clone());
        }
        self.site(a.range.start + range.start..a.range.start + range.end)
    }

    pub fn error(&self, a: &XAttr, e: ExprError) -> Report {
        let site = match e.offset {
            Some(at) if at <= a.value.len() => self.part(a, at..a.value.ceil_char_boundary(at + 1)),
            _ => self.site(a.range.clone()),
        };
        Report {
            suggestion: e.suggestion,
            ..site.report(e.kind)
        }
    }
}
