//! Structured error reports shared by every front-end stage.

use std::fmt::Write;

use crate::source::{SourceFile, Span};

/// No stage reports more than this many diagnostics for one file.
pub const MAX_DIAGNOSTICS: usize = 100;

/// Longest stretch of a source line shown in a rendered diagnostic.
const MAX_SNIPPET_CHARS: usize = 100;

/// Which stage found the problem.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    /// The text could not be split into tokens.
    Lexical,
    /// The tokens do not form a program.
    Syntax,
    /// The program is well formed but exceeds a fixed limit of the compiler.
    Limit,
    /// A name is unknown or declared twice.
    Name,
    /// A value is used where its type is not allowed.
    Type,
    /// The program failed while running.
    Runtime,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Category::Lexical => "lexical",
            Category::Syntax => "syntax",
            Category::Limit => "limit",
            Category::Name => "name",
            Category::Type => "type",
            Category::Runtime => "runtime",
        }
    }
}

/// One error. It carries a [`Span`] only; rendering needs the [`SourceFile`]
/// that the span refers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    pub category: Category,
    pub message: String,
    pub span: Span,
    /// Optional advice on how to fix the problem.
    pub help: Option<String>,
}

impl Diagnostic {
    pub fn new(category: Category, span: Span, message: impl Into<String>) -> Self {
        Diagnostic {
            category,
            message: message.into(),
            span,
            help: None,
        }
    }

    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Renders the message, location and offending source line:
    ///
    /// ```text
    /// error[syntax]: expected end of statement, got '('
    ///  --> example.rivet:1:4
    ///   |
    /// 1 | foo(1)
    ///   |    ^
    /// ```
    ///
    /// Control and text-direction characters from the source are replaced, so
    /// that a file cannot manipulate the terminal that displays the error.
    pub fn render(&self, file: &SourceFile) -> String {
        let start = file.location(self.span.start);
        let end = file.location(self.span.end.max(self.span.start));
        let line: Vec<char> = file.line_text(start.line).chars().collect();

        let first = start.column - 1;
        // A span that continues onto later lines is underlined to the line end.
        let width = if end.line == start.line {
            end.column - start.column
        } else {
            line.len().saturating_sub(first)
        }
        .max(1);

        // Show a window of very long lines.
        let skip = first.saturating_sub(MAX_SNIPPET_CHARS / 2);
        let shown: String = line.iter().skip(skip).take(MAX_SNIPPET_CHARS).collect();
        let before = if skip > 0 { "..." } else { "" };
        let after = if line.len() > skip + MAX_SNIPPET_CHARS {
            "..."
        } else {
            ""
        };

        let mut pad = " ".repeat(before.len());
        for i in skip..first {
            // Keep tabs so the caret lines up however wide the terminal draws them.
            pad.push(if line.get(i) == Some(&'\t') {
                '\t'
            } else {
                ' '
            });
        }
        let carets = "^".repeat(width.min(skip + MAX_SNIPPET_CHARS + 1 - first));

        let number = start.line.to_string();
        let gutter = " ".repeat(number.len());
        let mut out = String::new();
        // Writing to a String cannot fail.
        let _ = writeln!(
            out,
            "error[{}]: {}",
            self.category.as_str(),
            printable(&self.message)
        );
        let _ = writeln!(
            out,
            "{gutter}--> {}:{}:{}",
            file.name(),
            start.line,
            start.column
        );
        let _ = writeln!(out, "{gutter} |");
        let _ = writeln!(out, "{number} | {before}{}{after}", printable(&shown));
        let _ = writeln!(out, "{gutter} | {pad}{carets}");
        if let Some(help) = &self.help {
            let _ = writeln!(out, "{gutter} = help: {help}");
        }
        out
    }
}

/// Replaces characters that could change how a terminal displays text, one for
/// one so that columns are preserved.
fn printable(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\t' => c,
            '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}' => '\u{fffd}',
            c if c.is_control() => '\u{fffd}',
            c => c,
        })
        .collect()
}
