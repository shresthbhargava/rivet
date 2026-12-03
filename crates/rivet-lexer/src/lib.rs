pub mod token;
pub mod lexer;

// Re-export the most common types at the crate root for convenience.
// This lets other crates write `use rivet_lexer::Token` instead of
// `use rivet_lexer::token::Token`.
pub use token::{Token, TokenKind, Span};
pub use lexer::{Lexer, LexError};