pub mod diagnostic;
pub mod lexer;
pub mod source;
pub mod token;

// Re-export the most common types at the crate root for convenience.
// This lets other crates write `use rivet_lexer::Token` instead of
// `use rivet_lexer::token::Token`.
pub use diagnostic::{Category, Diagnostic, MAX_DIAGNOSTICS};
pub use lexer::Lexer;
pub use source::{Location, SourceFile, Span};
pub use token::{Token, TokenKind};
