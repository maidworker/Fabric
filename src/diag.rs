// custom compiler - trademarked by wudk

use crate::span::{SourceMap, Span};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
}

impl Severity {
    pub fn word(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Label {
    pub span: Span,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct Suggestion {
    pub span: Span,
    pub replacement: String,
    pub message: String,
}

#[derive(Clone, Debug)]
pub struct Diagnostic {
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
    pub span: Span,
    pub labels: Vec<Label>,
    pub notes: Vec<String>,
    pub suggestions: Vec<Suggestion>,
    pub incomplete: bool,
}

impl Diagnostic {
    pub fn suggest(&mut self, span: Span, replacement: impl Into<String>, message: impl Into<String>) -> &mut Self {
        self.suggestions.push(Suggestion {
            span,
            replacement: replacement.into(),
            message: message.into(),
        });
        self
    }

    pub fn label(&mut self, span: Span, message: impl Into<String>) -> &mut Self {
        self.labels.push(Label {
            span,
            message: message.into(),
        });
        self
    }

    pub fn note(&mut self, message: impl Into<String>) -> &mut Self {
        self.notes.push(message.into());
        self
    }

    pub fn mark_incomplete(&mut self) -> &mut Self {
        self.incomplete = true;
        self
    }
}

#[derive(Clone, Debug, Default)]
pub struct Diagnostics {
    items: Vec<Diagnostic>,
}

impl Diagnostics {
    pub fn new() -> Self {
        Self::default()
    }

    fn push(
        &mut self,
        severity: Severity,
        code: &'static str,
        span: Span,
        message: impl Into<String>,
    ) -> &mut Diagnostic {
        self.items.push(Diagnostic {
            severity,
            code,
            message: message.into(),
            span,
            labels: Vec::new(),
            notes: Vec::new(),
            suggestions: Vec::new(),
            incomplete: false,
        });
        self.items.last_mut().unwrap()
    }

    pub fn error(
        &mut self,
        code: &'static str,
        span: Span,
        message: impl Into<String>,
    ) -> &mut Diagnostic {
        self.push(Severity::Error, code, span, message)
    }

    pub fn warning(
        &mut self,
        code: &'static str,
        span: Span,
        message: impl Into<String>,
    ) -> &mut Diagnostic {
        self.push(Severity::Warning, code, span, message)
    }

    pub fn truncate(&mut self, len: usize) {
        self.items.truncate(len);
    }

    pub fn extend(&mut self, other: Diagnostics) {
        self.items.extend(other.items);
    }

    pub fn items(&self) -> &[Diagnostic] {
        &self.items
    }

    pub fn into_items(self) -> Vec<Diagnostic> {
        self.items
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn error_count(&self) -> usize {
        self.items
            .iter()
            .filter(|item| item.severity == Severity::Error)
            .count()
    }

    pub fn warning_count(&self) -> usize {
        self.items.len() - self.error_count()
    }

    pub fn has_errors(&self) -> bool {
        self.error_count() > 0
    }

    pub fn truncate_errors(&mut self, limit: usize) -> usize {
        let mut seen = 0usize;
        let mut dropped = 0usize;
        self.items.retain(|item| {
            if item.severity != Severity::Error {
                return true;
            }
            seen += 1;
            if seen > limit {
                dropped += 1;
                false
            } else {
                true
            }
        });
        dropped
    }

    pub fn sort(&mut self) {
        self.items
            .sort_by_key(|item| (item.span.file, item.span.start, item.severity));
        self.items.dedup_by(|later, earlier| {
            later.code == earlier.code && later.span == earlier.span && later.message == earlier.message
        });
    }

    pub fn is_incomplete_input(&self) -> bool {
        self.has_errors()
            && self
                .items
                .iter()
                .filter(|item| item.severity == Severity::Error)
                .all(|item| item.incomplete)
    }
}

fn paint(text: &str, code: &str, color: bool) -> String {
    if color {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

fn snippet(
    map: &SourceMap,
    span: Span,
    marker: char,
    message: &str,
    gutter: usize,
    color: bool,
    tint: &str,
) -> String {
    let Some(file) = map.get(span.file) else {
        return String::new();
    };
    let start = file.locate(span.start);
    let end = file.locate(span.end);
    let text = file.line_text(start.line);
    let width = if end.line == start.line {
        end.column.saturating_sub(start.column).max(1)
    } else {
        text.chars().count().saturating_sub(start.column - 1).max(1)
    };
    let pad = " ".repeat(gutter);
    let number = format!("{:>width$}", start.line, width = gutter);
    let bar = paint("|", "34", color);
    let mut out = String::new();
    out.push_str(&format!("{} {} {}\n", paint(&number, "34", color), bar, text));
    let mut underline = marker.to_string().repeat(width);
    if !message.is_empty() {
        underline.push(' ');
        underline.push_str(message);
    }
    out.push_str(&format!(
        "{pad} {bar} {}{}\n",
        " ".repeat(start.column - 1),
        paint(&underline, tint, color)
    ));
    out
}

pub fn render(map: &SourceMap, diagnostic: &Diagnostic, color: bool) -> String {
    let (tint, head) = match diagnostic.severity {
        Severity::Error => ("1;31", "1;31"),
        Severity::Warning => ("1;33", "1;33"),
    };
    let mut out = String::new();
    out.push_str(&format!(
        "{}: {}\n",
        paint(
            &format!("{}[{}]", diagnostic.severity.word(), diagnostic.code),
            head,
            color
        ),
        paint(&diagnostic.message, "1", color)
    ));

    let mut lines = vec![map.locate(diagnostic.span).line];
    lines.extend(diagnostic.labels.iter().map(|label| map.locate(label.span).line));
    let gutter = lines
        .iter()
        .map(|line| line.to_string().len())
        .max()
        .unwrap_or(1);
    let pad = " ".repeat(gutter);

    let at = map.locate(diagnostic.span);
    out.push_str(&format!(
        "{pad}{} {}:{}:{}\n",
        paint("-->", "34", color),
        map.name(diagnostic.span.file),
        at.line,
        at.column
    ));
    out.push_str(&format!("{pad} {}\n", paint("|", "34", color)));
    out.push_str(&snippet(map, diagnostic.span, '^', "", gutter, color, tint));

    for label in &diagnostic.labels {
        if label.span.file != diagnostic.span.file {
            let there = map.locate(label.span);
            out.push_str(&format!(
                "{pad}{} {}:{}:{}\n",
                paint("-->", "34", color),
                map.name(label.span.file),
                there.line,
                there.column
            ));
        }
        out.push_str(&format!("{pad} {}\n", paint("|", "34", color)));
        out.push_str(&snippet(map, label.span, '-', &label.message, gutter, color, "1;36"));
    }

    for note in &diagnostic.notes {
        out.push_str(&format!(
            "{pad} {} {}: {}\n",
            paint("=", "34", color),
            paint("note", "1", color),
            note
        ));
    }
    for suggestion in &diagnostic.suggestions {
        out.push_str(&format!(
            "{pad} {} {}: {}\n",
            paint("=", "34", color),
            paint("help", "1;32", color),
            suggestion.message
        ));
        if let Some(fixed) = apply_to_line(map, suggestion) {
            let number = map.locate(suggestion.span).line;
            out.push_str(&format!(
                "{} {} {}\n",
                paint(&format!("{:>width$}", number, width = gutter), "34", color),
                paint("|", "34", color),
                paint(&fixed, "32", color)
            ));
        }
    }
    out
}

fn apply_to_line(map: &SourceMap, suggestion: &Suggestion) -> Option<String> {
    let file = map.get(suggestion.span.file)?;
    let start = file.locate(suggestion.span.start);
    let end = file.locate(suggestion.span.end);
    if start.line != end.line {
        return None;
    }
    let text = file.line_text(start.line);
    let chars: Vec<char> = text.chars().collect();
    let from = start.column.saturating_sub(1).min(chars.len());
    let to = end.column.saturating_sub(1).clamp(from, chars.len());
    let mut fixed: String = chars[..from].iter().collect();
    fixed.push_str(&suggestion.replacement);
    fixed.extend(chars[to..].iter());
    Some(fixed)
}

pub fn render_short(map: &SourceMap, diagnostic: &Diagnostic) -> String {
    let at = map.locate(diagnostic.span);
    format!(
        "{}:{}:{}: {}[{}]: {}",
        map.name(diagnostic.span.file),
        at.line,
        at.column,
        diagnostic.severity.word(),
        diagnostic.code,
        diagnostic.message
    )
}

pub fn json_escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for character in text.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn json_span(map: &SourceMap, span: Span) -> String {
    let start = map.locate(span);
    let end = map.locate_end(span);
    format!(
        "\"file\":{},\"line\":{},\"column\":{},\"end_line\":{},\"end_column\":{}",
        json_escape(map.name(span.file)),
        start.line,
        start.column,
        end.line,
        end.column
    )
}

pub fn render_json(map: &SourceMap, diagnostics: &Diagnostics) -> String {
    let mut out = String::from("[");
    for (index, item) in diagnostics.items().iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        let start = map.locate(item.span);
        let end = map.locate_end(item.span);
        out.push_str(&format!(
            "{{\"severity\":{},\"code\":{},\"message\":{},\"file\":{},\"line\":{},\"column\":{},\"end_line\":{},\"end_column\":{},\"notes\":[{}],\"labels\":[{}],\"suggestions\":[{}]}}",
            json_escape(item.severity.word()),
            json_escape(item.code),
            json_escape(&item.message),
            json_escape(map.name(item.span.file)),
            start.line,
            start.column,
            end.line,
            end.column,
            item.notes
                .iter()
                .map(|note| json_escape(note))
                .collect::<Vec<_>>()
                .join(","),
            item.labels
                .iter()
                .map(|label| format!("{{{},\"message\":{}}}", json_span(map, label.span), json_escape(&label.message)))
                .collect::<Vec<_>>()
                .join(","),
            item.suggestions
                .iter()
                .map(|suggestion| format!(
                    "{{{},\"message\":{},\"replacement\":{}}}",
                    json_span(map, suggestion.span),
                    json_escape(&suggestion.message),
                    json_escape(&suggestion.replacement)
                ))
                .collect::<Vec<_>>()
                .join(",")
        ));
    }
    out.push(']');
    out
}

pub fn render_all(map: &SourceMap, diagnostics: &Diagnostics, color: bool) -> String {
    let mut out = String::new();
    for item in diagnostics.items() {
        out.push_str(&render(map, item, color));
        out.push('\n');
    }
    let mut explained: Vec<&str> = Vec::new();
    for item in diagnostics.items() {
        if item.severity == Severity::Error
            && crate::codes::lookup(item.code).is_some()
            && !explained.contains(&item.code)
            && explained.len() < 5
        {
            explained.push(item.code);
        }
    }
    if !explained.is_empty() {
        out.push_str(&format!(
            "{}: run `fabric explain {}` for a detailed explanation\n",
            paint("help", "1;32", color),
            explained.join("`, `fabric explain ")
        ));
    }
    out
}

pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.iter().enumerate() {
        let mut current = vec![i + 1];
        for (j, cb) in b.iter().enumerate() {
            let cost = if ca == cb { 0 } else { 1 };
            current.push(
                (previous[j] + cost)
                    .min(previous[j + 1] + 1)
                    .min(current[j] + 1),
            );
        }
        previous = current;
    }
    previous[b.len()]
}

pub fn closest<'a>(target: &str, candidates: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (target.chars().count() / 3).max(1);
    candidates
        .map(|candidate| (edit_distance(target, candidate), candidate))
        .filter(|(distance, _)| *distance <= limit)
        .min_by_key(|(distance, candidate)| (*distance, candidate.len()))
        .map(|(_, candidate)| candidate)
}
