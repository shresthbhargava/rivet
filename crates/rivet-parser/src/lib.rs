pub mod ast;
pub mod parser;

pub use ast::*;
pub use parser::{Parser, MAX_NESTING_DEPTH, MAX_OPERATORS_PER_EXPRESSION};
// Everything needed to consume the parser's output.
pub use rivet_lexer::{Category, Diagnostic, Location, SourceFile, Span, MAX_DIAGNOSTICS};

/// Lexes and parses a source string.
///
/// Returns the program only if there were no errors. Otherwise returns the
/// diagnostics of both stages in source order, at most [`MAX_DIAGNOSTICS`].
pub fn parse_source(source: &str) -> Result<Program, Vec<Diagnostic>> {
    let (tokens, mut diagnostics) = rivet_lexer::Lexer::new(source).tokenize();
    let (program, syntax) = Parser::new(tokens).parse();
    diagnostics.extend(syntax);

    if diagnostics.is_empty() {
        return Ok(program);
    }
    diagnostics.sort_by_key(|d| d.span.start);
    diagnostics.truncate(MAX_DIAGNOSTICS);
    Err(diagnostics)
}
