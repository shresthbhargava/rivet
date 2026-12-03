pub mod ast;
pub mod parser;

pub use ast::*;
pub use parser::{Parser, ParseError};

/// Convenience function: lex and parse a source string in one step.
pub fn parse_source(source: &str) -> Result<ast::Program, String> {
    let mut lexer = rivet_lexer::Lexer::new(source);
    let tokens = lexer.tokenize().map_err(|e| format!("lex error: {} (line {}, col {})", e.message, e.line, e.column))?;
    let mut parser = Parser::new(tokens);
    parser.parse().map_err(|e| format!("parse error: {} (line {}, col {})", e.message, e.span.line, e.span.column))
}