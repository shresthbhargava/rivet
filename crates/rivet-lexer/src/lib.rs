pub mod lexer;
pub mod token;

// Re-export the most common types at the crate root for convenience.
// This lets other crates write `use rivet_lexer::Token` instead of
// `use rivet_lexer::token::Token`.
pub use lexer::{LexError, Lexer};
pub use token::{Span, Token, TokenKind};
